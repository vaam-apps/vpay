//! The paged form, as a pure state machine: which page the payer is on, what
//! each page shows, and what each tap does. It never touches the network, the
//! clock or the store (the caller hands in `now` and the remembered numbers),
//! so every transition is a unit test.
//!
//! Pages: choose a method, then one page per field of that method (the phone
//! number may open a country page), then a review. The waiting and the result
//! pages belong to `flow.rs`, which owns the network.
//!
//! Everything a view draws is decided here: the grouping of the digits as they
//! are typed, the brand of a card, the countries on offer, the helper line
//! under a field, which cells an expiry or a security code has. The views draw
//! what they are given.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::card::{self, Brand};
use crate::fields::{self, FieldKind, Invalid};
use crate::flow::View;
use crate::i18n::Words;
use crate::model::Rail;
use crate::phone::{self, Country, Layout};

/// What the payer did.
#[derive(Clone, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Input {
    /// A method card was tapped.
    SelectMethod { code: String },
    /// The field page's text changed. The core formats it and answers with the
    /// view to draw (the digits grouped, the brand, the helper line).
    SetField { value: String },
    /// The "remember this number" switch was toggled.
    SetRemember { remember: bool },
    /// The country button, on the phone page.
    OpenCountries,
    /// The country page's search text changed.
    SearchCountries { query: String },
    /// A country was chosen on the country page.
    PickCountry { region: String },
    /// A "Change" on the review page; `target` is the row's own.
    Change { target: String },
    /// Continue, on a field page. The core validates the value first.
    Next,
    /// Back one page.
    Back,
    /// Pay, on the review page.
    Pay,
    /// The payer wants out: Close, the scrim, a swipe down or the system back
    /// gesture. Before Pay it leaves; while waiting it asks "Stop waiting?".
    Cancel,
    /// Leave now, with no question. The host's own `dismiss`.
    Close,
    /// One second passed while waiting: redraw the time left. Local, no network.
    Tick,
    /// "Keep waiting", on the "Stop waiting?" dialog.
    KeepWaiting,
    /// "Stop waiting", on the "Stop waiting?" dialog.
    StopWaiting,
    /// "Try again", on a payment that was not paid.
    TryAgain,
    /// "Use another method", on a payment that was not paid.
    OtherMethod,
}

/// Names the tap, never the text the payer typed.
impl std::fmt::Debug for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SelectMethod { code } => {
                f.debug_struct("SelectMethod").field("code", code).finish()
            }
            Self::SetField { .. } => f.write_str("SetField"),
            Self::SetRemember { remember } => f
                .debug_struct("SetRemember")
                .field("remember", remember)
                .finish(),
            Self::OpenCountries => f.write_str("OpenCountries"),
            Self::SearchCountries { .. } => f.write_str("SearchCountries"),
            Self::PickCountry { region } => f
                .debug_struct("PickCountry")
                .field("region", region)
                .finish(),
            Self::Change { target } => f.debug_struct("Change").field("target", target).finish(),
            Self::Next => f.write_str("Next"),
            Self::Back => f.write_str("Back"),
            Self::Pay => f.write_str("Pay"),
            Self::Cancel => f.write_str("Cancel"),
            Self::Close => f.write_str("Close"),
            Self::Tick => f.write_str("Tick"),
            Self::KeepWaiting => f.write_str("KeepWaiting"),
            Self::StopWaiting => f.write_str("StopWaiting"),
            Self::TryAgain => f.write_str("TryAgain"),
            Self::OtherMethod => f.write_str("OtherMethod"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MethodKind {
    MobileMoney,
    Card,
    Other,
}

/// The 44dp tile at the start of a list row: a brand's colours and letters, a
/// glyph from the sheet's own set, an initial, or the rail's own icon (drawn
/// first when it is there).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileView {
    /// `card`, `phone`, `calendar`, `clock`, `help`, `receipt`, `bookmark`.
    pub glyph: Option<&'static str>,
    pub text: Option<String>,
    /// `#rrggbb`. Absent: the host's own tonal tile.
    pub background: Option<&'static str>,
    pub foreground: Option<&'static str>,
    pub icon_url: Option<String>,
}

impl TileView {
    pub fn glyph(name: &'static str) -> Self {
        Self {
            glyph: Some(name),
            ..Self::default()
        }
    }

    /// The tile of a rail: MTN yellow, Orange orange, the card glyph, else the
    /// initial of its name.
    pub fn of_rail(code: &str, label: &str, kind: MethodKind, icon_url: Option<String>) -> Self {
        let mut tile = match crate::rails::Brand::of(code).map(crate::rails::Brand::tile) {
            Some((text, background, foreground)) => Self {
                text: Some(text.into()),
                background: Some(background),
                foreground: Some(foreground),
                ..Self::default()
            },
            None if kind == MethodKind::Card => Self::glyph("card"),
            None => Self {
                text: Some(label.chars().take(1).collect::<String>().to_uppercase()),
                ..Self::default()
            },
        };
        tile.icon_url = icon_url;
        tile
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodView {
    pub code: String,
    pub label: String,
    /// The line under the name: "Pay from your MoMo number".
    pub subtitle: String,
    pub icon_url: Option<String>,
    pub kind: MethodKind,
    pub tile: TileView,
}

/// What ends a row: nothing, a chevron, a "Change" or a switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Trailing {
    None,
    #[serde(rename_all = "camelCase")]
    Change {
        label: String,
        /// Sent back as `Input::Change`.
        target: String,
    },
    #[serde(rename_all = "camelCase")]
    Switch {
        checked: bool,
        hint: String,
    },
}

/// One row of a segmented list: a tile, a small label over a value, a trailing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRow {
    pub tile: Option<TileView>,
    pub label: String,
    pub value: String,
    pub trailing: Trailing,
}

/// A flag, as bands the view paints.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagView {
    pub layout: Layout,
    pub colors: Vec<&'static str>,
    pub weights: Vec<u8>,
    pub star: bool,
}

impl FlagView {
    fn of(country: &Country) -> Self {
        Self {
            layout: country.flag.layout,
            colors: country.flag.colors.to_vec(),
            weights: country.flag.weights.to_vec(),
            star: country.flag.star,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandView {
    pub code: Brand,
    pub label: &'static str,
    /// The mark drawn at the end of the card field.
    pub mark: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellView {
    pub text: String,
    /// The cell the next digit goes into.
    pub active: bool,
}

/// How the input is drawn. The core decides what it holds.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "style", rename_all = "camelCase")]
pub enum InputView {
    /// One field with a country button at its start.
    #[serde(rename_all = "camelCase")]
    Phone {
        region: String,
        dial: String,
        flag: FlagView,
        /// More than one country is on offer: the button opens the country page.
        can_choose: bool,
        button_label: String,
    },
    /// One field with a card icon at its start and the brand at its end.
    #[serde(rename_all = "camelCase")]
    Card { brand: Option<BrandView> },
    /// One cell per group (the expiry) or per digit (the security code).
    #[serde(rename_all = "camelCase")]
    Cells {
        cells: Vec<CellView>,
        separator: Option<&'static str>,
        masked: bool,
    },
    /// Any other field: one plain box.
    Text,
}

/// The line under a field.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Helper {
    pub text: String,
    /// Drawn with a check icon.
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldView {
    pub name: String,
    /// `phone`, `text`, `email`, `card_number`, `expiry` or `cvc`: the keyboard.
    pub kind: &'static str,
    /// For a screen reader: the field is not labelled on screen.
    pub label: String,
    /// The placeholder.
    pub hint: String,
    /// What the field holds, formatted. A security code is never put back.
    pub value: String,
    /// The most digits the host's input may hold, for the cells.
    pub max_len: usize,
    pub error: Option<String>,
    pub helper: Option<Helper>,
    pub input: InputView,
}

/// What every page of the form shares: the order strip and the frame's words.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chrome {
    pub merchant: String,
    pub initial: String,
    /// What is being bought: the strip's second line.
    pub item: Option<String>,
    pub amount_text: String,
    /// `#rrggbb` from the deployment's `primary_color`.
    pub accent: Option<String>,
    /// PNG or JPEG bytes of the deployment's logo, base64: drawn in the tile.
    pub logo_base64: Option<String>,
    pub back_label: String,
    pub close_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsupportedMethodView {
    pub code: String,
    pub label: String,
    pub reason: crate::rails::Unsupported,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChooseMethodPage {
    pub chrome: Chrome,
    pub title: String,
    pub methods: Vec<MethodView>,
    pub unsupported: Vec<UnsupportedMethodView>,
    pub none_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldPage {
    pub chrome: Chrome,
    /// A previous page exists.
    pub back: bool,
    pub method: MethodView,
    /// 1-based.
    pub index: usize,
    pub total: usize,
    pub title: String,
    /// "Step 1 of 3. The digits on the front."
    pub support: String,
    pub field: FieldView,
    pub next_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryRow {
    pub region: String,
    pub name: String,
    pub dial: String,
    pub flag: FlagView,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryPage {
    pub chrome: Chrome,
    pub title: String,
    pub support: String,
    pub search_label: String,
    pub query: String,
    pub countries: Vec<CountryRow>,
    pub none_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPage {
    pub chrome: Chrome,
    pub back: bool,
    pub title: String,
    pub rows: Vec<ListRow>,
    pub problem: Option<String>,
    pub pay_label: String,
}

/// A field the selected method asks for.
#[derive(Debug, Clone)]
struct FieldDef {
    name: String,
    kind: FieldKind,
    label: String,
    hint: String,
    required: bool,
}

/// The names a rail goes by in the sentences around its number.
#[derive(Debug, Clone)]
struct RailWords {
    /// "MTN MoMo": in "Your MTN MoMo number".
    short: String,
    /// "MTN": the one who sends the prompt.
    operator: String,
    /// "MoMo": "Pay from your MoMo number" and "Enter your MoMo PIN".
    wallet: String,
    /// "An MTN number".
    helper: String,
}

#[derive(Debug, Clone)]
struct Method {
    view: MethodView,
    fields: Vec<FieldDef>,
    countries: Vec<Country>,
    words: RailWords,
    ussd: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    Choose,
    Field(usize),
    Country(usize),
    Review,
}

/// What the caller does after a tap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Draw the wizard's current page.
    Show,
    /// Held, nothing to redraw.
    Quiet,
    /// Send the confirm call.
    Pay(Box<Payment>),
    /// The payer left.
    Leave,
}

/// What the waiting and the result pages say about what was sent.
#[derive(Clone, PartialEq, Eq)]
pub struct PaySummary {
    pub method_label: String,
    pub tile: TileView,
    /// "MoMo": the wallet's name in "Enter your MoMo PIN".
    pub wallet: String,
    pub operator: String,
    /// The row under "Tried with": its label and value ("From the number",
    /// "+237 6 70 12 34 00").
    pub detail: Option<(String, String)>,
    /// The payer's number, shown whole, when the method takes one.
    pub phone: Option<String>,
    pub ussd: Option<String>,
}

/// What the confirm call carries: the rail and its canonical field values.
#[derive(Clone, PartialEq, Eq)]
pub struct Payment {
    pub rail: String,
    pub fields: Vec<(String, String)>,
    /// The canonical phone, when a phone field is among them: the only value
    /// that may be remembered.
    pub phone: Option<String>,
    pub remember: bool,
    pub summary: PaySummary,
}

/// Names the rail, never a value.
impl std::fmt::Debug for Payment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Payment")
            .field("rail", &self.rail)
            .finish_non_exhaustive()
    }
}

pub struct Wizard {
    methods: Vec<Method>,
    unsupported: Vec<UnsupportedMethodView>,
    legend: String,
    none_text: Option<String>,
    at: At,
    selected: Option<usize>,
    /// What each field of the selected method holds, kept bare: a phone's
    /// national digits, a card's digits, the expiry's four digits.
    values: Vec<String>,
    /// Which of the method's countries each field uses.
    regions: Vec<usize>,
    country_query: String,
    /// The field page was opened from the review's "Change": Continue and Back
    /// both go back to the review.
    editing: bool,
    /// The field page's error, or the review page's problem.
    problem: Option<String>,
    remember: bool,
    memory: bool,
    /// Canonical numbers remembered per rail code, when the deployment allows.
    remembered: BTreeMap<String, String>,
    registry: &'static [Country],
    words: Words,
    pay_label: String,
    chrome: Chrome,
}

fn method_kind(rail: &Rail) -> MethodKind {
    let kinds: Vec<FieldKind> = rail
        .fields
        .iter()
        .map(|f| FieldKind::parse(&f.kind))
        .collect();
    if kinds.contains(&FieldKind::CardNumber) {
        MethodKind::Card
    } else if !kinds.is_empty() && kinds.iter().all(|k| *k == FieldKind::Phone) {
        MethodKind::MobileMoney
    } else {
        MethodKind::Other
    }
}

/// Everything [`Wizard::new`] needs besides the rails.
pub struct WizardSetup<'a> {
    pub words: Words,
    pub amount_text: String,
    pub chrome: Chrome,
    /// `page_memory` is on.
    pub memory: bool,
    /// Whether a remembered record exists, for the switch's first state.
    pub has_record: bool,
    /// Canonical remembered numbers by rail code.
    pub remembered: BTreeMap<String, String>,
    /// The countries this build knows (`phone::COUNTRIES`).
    pub registry: &'static [Country],
    pub supported: &'a [Rail],
    pub unsupported: &'a [(Rail, crate::rails::Unsupported)],
}

fn digits(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

fn rail_words(w: &Words, code: &str, label: &str) -> RailWords {
    let code = crate::rails::words_code(code);
    let pick = |suffix: &str, fallback: &str| {
        w.find(&format!("rail.{code}.{suffix}"), &[])
            .unwrap_or_else(|| fallback.to_owned())
    };
    RailWords {
        short: pick("short", label),
        operator: pick("operator", label),
        wallet: pick("wallet", label),
        helper: w
            .find(&format!("rail.{code}.helper"), &[])
            .unwrap_or_else(|| w.text("phone.helper", &[])),
    }
}

impl Wizard {
    pub fn new(setup: WizardSetup<'_>) -> Self {
        let w = &setup.words;
        let methods: Vec<Method> = setup
            .supported
            .iter()
            .map(|r| {
                let label = w.rail_label(&r.code, r.display_name.as_ref().map(|d| (&d.en, &d.fr)));
                let kind = method_kind(r);
                let words = rail_words(w, &r.code, &label);
                let fields = r
                    .fields
                    .iter()
                    .map(|f| {
                        let kind = FieldKind::parse(&f.kind);
                        let wire = kind.as_wire();
                        let label_key = f.label_key.clone().unwrap_or_else(|| match kind {
                            FieldKind::Phone => "msisdn.label".into(),
                            _ => format!("field.{wire}.label"),
                        });
                        let mut label = w.text(&label_key, &[]);
                        if label == label_key {
                            label = w.text(&format!("field.{wire}.label"), &[]);
                        }
                        let hint = match kind {
                            FieldKind::Phone => String::new(),
                            _ => w
                                .find(&format!("field.{wire}.hint"), &[])
                                .unwrap_or_default(),
                        };
                        FieldDef {
                            name: f.name.clone(),
                            kind,
                            label,
                            hint,
                            required: f.required,
                        }
                    })
                    .collect();
                // The rail's own countries, among the ones this build knows;
                // with none named, every one it knows.
                let mut countries: Vec<Country> = r
                    .countries
                    .iter()
                    .filter_map(|c| phone::find(setup.registry, c).copied())
                    .collect();
                if countries.is_empty() {
                    countries = setup.registry.to_vec();
                }
                if countries.is_empty() {
                    countries = phone::COUNTRIES.to_vec();
                }
                let subtitle = match kind {
                    MethodKind::Card => w.text("method.sub.card", &[]),
                    MethodKind::MobileMoney => {
                        w.text("method.sub.phone", &[("wallet", &words.wallet)])
                    }
                    MethodKind::Other => String::new(),
                };
                Method {
                    view: MethodView {
                        code: r.code.clone(),
                        subtitle,
                        icon_url: r.icon_url.clone(),
                        kind,
                        tile: TileView::of_rail(&r.code, &label, kind, r.icon_url.clone()),
                        label,
                    },
                    fields,
                    countries,
                    words,
                    ussd: r.ussd.clone().filter(|u| !u.trim().is_empty()),
                }
            })
            .collect();
        let unsupported = setup
            .unsupported
            .iter()
            .map(|(r, why)| {
                let label = w.rail_label(&r.code, r.display_name.as_ref().map(|d| (&d.en, &d.fr)));
                UnsupportedMethodView {
                    code: r.code.clone(),
                    reason: *why,
                    text: w.text("rail.unsupported", &[("rail", &label)]),
                    label,
                }
            })
            .collect();
        let none_text = methods.is_empty().then(|| w.text("rail.none", &[]));
        let mut wizard = Self {
            legend: w.text("choose.title", &[]),
            pay_label: w.text("pay", &[("amount", &setup.amount_text)]),
            methods,
            unsupported,
            none_text,
            at: At::Choose,
            selected: None,
            values: Vec::new(),
            regions: Vec::new(),
            country_query: String::new(),
            editing: false,
            problem: None,
            remember: setup.memory && setup.has_record,
            memory: setup.memory,
            remembered: setup.remembered,
            registry: setup.registry,
            words: setup.words,
            chrome: setup.chrome,
        };
        // One method to take: nothing to choose.
        if wizard.methods.len() == 1 {
            wizard.pick(0);
        }
        wizard
    }

    fn single(&self) -> bool {
        self.methods.len() == 1
    }

    fn pick(&mut self, index: usize) {
        self.selected = Some(index);
        self.problem = None;
        self.editing = false;
        let method = &self.methods[index];
        let mut values = Vec::new();
        let mut regions = Vec::new();
        for f in &method.fields {
            let mut region = 0;
            let mut value = String::new();
            if f.kind == FieldKind::Phone
                && let Some(canonical) = self.remembered.get(&method.view.code)
                && let Some((country, national)) = phone::split(self.registry, canonical)
                && let Some(at) = method
                    .countries
                    .iter()
                    .position(|c| c.region == country.region)
            {
                region = at;
                value = national.to_owned();
            }
            values.push(value);
            regions.push(region);
        }
        self.at = if method.fields.is_empty() {
            At::Review
        } else {
            At::Field(0)
        };
        self.values = values;
        self.regions = regions;
    }

    fn current(&self) -> Option<&Method> {
        self.selected.and_then(|i| self.methods.get(i))
    }

    fn country_of(&self, i: usize) -> Country {
        self.current()
            .and_then(|m| m.countries.get(self.regions.get(i).copied().unwrap_or(0)))
            .copied()
            .unwrap_or(phone::CAMEROON)
    }

    /// The brand of the card number the payer typed, if the method has one.
    fn card_brand(&self) -> Option<Brand> {
        let m = self.current()?;
        let at = m
            .fields
            .iter()
            .position(|f| f.kind == FieldKind::CardNumber)?;
        card::detect(self.values.get(at)?)
    }

    fn code_len(&self) -> usize {
        self.card_brand().map_or(3, Brand::code_len)
    }

    /// The bare form of what was typed: the digits a field keeps.
    fn clean(&self, i: usize, raw: &str) -> String {
        let Some(kind) = self.current().map(|m| m.fields[i].kind) else {
            return String::new();
        };
        match kind {
            FieldKind::Phone => phone::national_digits(&self.country_of(i), raw),
            FieldKind::CardNumber => {
                let all = digits(raw);
                let max = card::max_digits(card::detect(&all));
                all.chars().take(max).collect()
            }
            FieldKind::Expiry => digits(raw).chars().take(4).collect(),
            FieldKind::Cvc => digits(raw).chars().take(self.code_len()).collect(),
            FieldKind::Text | FieldKind::Email => raw.chars().take(128).collect(),
        }
    }

    /// The canonical value of field `i`, or why it is refused.
    fn check(&self, i: usize, now: i64) -> Result<String, Invalid> {
        let Some(m) = self.current() else {
            return Ok(String::new());
        };
        let f = &m.fields[i];
        let held = self.values.get(i).map_or("", String::as_str);
        match f.kind {
            FieldKind::Phone if !held.trim().is_empty() => {
                phone::normalize(&self.country_of(i), held).ok_or(Invalid::Format)
            }
            FieldKind::Cvc if !held.is_empty() => {
                if held.len() == self.code_len() {
                    Ok(held.to_owned())
                } else {
                    Err(Invalid::Format)
                }
            }
            kind => fields::validate(kind, held, f.required, now),
        }
    }

    /// The canonical values of every field of the selected method, or the page
    /// of the first one that is refused.
    fn canonical(&self, now: i64) -> Result<Vec<String>, (usize, Invalid)> {
        let Some(m) = self.current() else {
            return Ok(Vec::new());
        };
        (0..m.fields.len())
            .map(|i| self.check(i, now).map_err(|e| (i, e)))
            .collect()
    }

    fn problem_text(&self, i: usize, why: Invalid) -> String {
        let Some(m) = self.current() else {
            return String::new();
        };
        let kind = m.fields[i].kind;
        match why {
            Invalid::Required => self.words.text("field.required", &[]),
            Invalid::Format if kind == FieldKind::Phone => {
                let c = self.country_of(i);
                self.words.text(
                    "msisdn.invalid",
                    &[
                        ("country", c.name(self.words.locale().french)),
                        ("example", &phone::format_national(&c, c.example)),
                    ],
                )
            }
            Invalid::Format => self.words.text(kind.invalid_key(), &[]),
        }
    }

    /// Applies one tap. `now` is the unix time, for the expiry check.
    pub fn handle(&mut self, input: Input, now: i64) -> Step {
        match input {
            Input::Close | Input::Cancel => Step::Leave,
            Input::Tick
            | Input::KeepWaiting
            | Input::StopWaiting
            | Input::TryAgain
            | Input::OtherMethod => Step::Quiet,
            Input::SelectMethod { code } => {
                if self.at == At::Choose
                    && let Some(i) = self.methods.iter().position(|m| m.view.code == code)
                {
                    self.pick(i);
                }
                Step::Show
            }
            Input::SetField { value } => {
                if let At::Field(i) = self.at
                    && i < self.values.len()
                {
                    self.values[i] = self.clean(i, &value);
                    self.problem = None;
                }
                Step::Show
            }
            Input::SetRemember { remember } => {
                if self.memory {
                    self.remember = remember;
                }
                Step::Show
            }
            Input::OpenCountries => {
                if let At::Field(i) = self.at
                    && self.can_choose_country(i)
                {
                    self.country_query.clear();
                    self.at = At::Country(i);
                }
                Step::Show
            }
            Input::SearchCountries { query } => {
                if matches!(self.at, At::Country(_)) {
                    self.country_query = query.chars().take(64).collect();
                }
                Step::Show
            }
            Input::PickCountry { region } => {
                if let At::Country(i) = self.at {
                    if let Some(m) = self.current()
                        && let Some(at) = m
                            .countries
                            .iter()
                            .position(|c| c.region.eq_ignore_ascii_case(&region))
                    {
                        self.regions[i] = at;
                        // The digits stay; the grouping and the length are the new country's.
                        let held = self.values[i].clone();
                        self.values[i] = self.clean(i, &held);
                    }
                    self.at = At::Field(i);
                }
                Step::Show
            }
            Input::Change { target } => {
                if self.at != At::Review {
                    return Step::Show;
                }
                if target == "method" {
                    if !self.single() {
                        self.at = At::Choose;
                    }
                } else if let Some(i) = target
                    .strip_prefix("field:")
                    .and_then(|n| n.parse::<usize>().ok())
                    && self.current().is_some_and(|m| i < m.fields.len())
                {
                    self.problem = None;
                    self.editing = true;
                    self.at = At::Field(i);
                }
                Step::Show
            }
            Input::Next => match self.at {
                At::Field(i) => {
                    let Some(count) = self.current().map(|m| m.fields.len()) else {
                        return Step::Show;
                    };
                    match self.check(i, now) {
                        Ok(_) => {
                            self.problem = None;
                            self.at = if self.editing {
                                self.editing = false;
                                At::Review
                            } else if i + 1 < count {
                                At::Field(i + 1)
                            } else {
                                At::Review
                            };
                        }
                        Err(why) => self.problem = Some(self.problem_text(i, why)),
                    }
                    Step::Show
                }
                At::Review => self.pay(now),
                At::Choose | At::Country(_) => Step::Show,
            },
            Input::Pay => {
                if self.at == At::Review {
                    self.pay(now)
                } else {
                    Step::Show
                }
            }
            Input::Back => {
                self.problem = None;
                match self.at {
                    At::Choose => Step::Leave,
                    At::Country(i) => {
                        self.at = At::Field(i);
                        Step::Show
                    }
                    _ if self.editing => {
                        self.editing = false;
                        self.at = At::Review;
                        Step::Show
                    }
                    At::Field(0) => self.back_to_choice(),
                    At::Field(i) => {
                        self.go_to_field(i - 1);
                        Step::Show
                    }
                    At::Review => match self.current().map_or(0, |m| m.fields.len()) {
                        0 => self.back_to_choice(),
                        n => {
                            self.go_to_field(n - 1);
                            Step::Show
                        }
                    },
                }
            }
        }
    }

    /// Back onto a field page. A card detail is typed again, never kept.
    fn go_to_field(&mut self, i: usize) {
        self.at = At::Field(i);
        let secret = self.current().is_some_and(|m| m.fields[i].kind.is_secret());
        if secret && let Some(slot) = self.values.get_mut(i) {
            slot.clear();
        }
    }

    /// Back from the first page of a method: the choice, unless there was none.
    fn back_to_choice(&mut self) -> Step {
        if self.single() {
            Step::Leave
        } else {
            self.at = At::Choose;
            Step::Show
        }
    }

    /// A review with no fields before it.
    fn review_is_first(&self) -> bool {
        self.current().is_none_or(|m| m.fields.is_empty())
    }

    fn can_choose_country(&self, i: usize) -> bool {
        self.current().is_some_and(|m| {
            m.fields.get(i).is_some_and(|f| f.kind == FieldKind::Phone) && m.countries.len() > 1
        })
    }

    fn summary(&self, now: i64) -> Option<PaySummary> {
        let m = self.current()?;
        let values = self.canonical(now).ok()?;
        let mut phone_display = None;
        let mut detail = None;
        for (def, value) in m.fields.iter().zip(&values) {
            match def.kind {
                FieldKind::Phone if !value.is_empty() => {
                    let shown = fields::mask(def.kind, value);
                    detail = Some((self.words.text("review.number", &[]), shown.clone()));
                    phone_display = Some(shown);
                }
                FieldKind::CardNumber if !value.is_empty() => {
                    detail = Some((self.words.text("review.method", &[]), self.card_text(value)));
                }
                _ => {}
            }
        }
        Some(PaySummary {
            method_label: m.view.label.clone(),
            tile: m.view.tile.clone(),
            wallet: m.words.wallet.clone(),
            operator: m.words.operator.clone(),
            detail,
            phone: phone_display,
            ussd: m.ussd.clone(),
        })
    }

    /// `Visa ···· 4242`.
    fn card_text(&self, number: &str) -> String {
        let name = card::detect(number).map_or_else(
            || self.words.text("rail.card", &[]),
            |b| b.label().to_owned(),
        );
        format!("{name} ···· {}", &number[number.len().saturating_sub(4)..])
    }

    fn pay(&mut self, now: i64) -> Step {
        let Some(m) = self.current() else {
            return Step::Show;
        };
        let rail = m.view.code.clone();
        let defs: Vec<(String, FieldKind)> =
            m.fields.iter().map(|f| (f.name.clone(), f.kind)).collect();
        match self.canonical(now) {
            Ok(values) => {
                let Some(summary) = self.summary(now) else {
                    return Step::Show;
                };
                let mut phone = None;
                let mut fields = Vec::new();
                for ((name, kind), value) in defs.into_iter().zip(values) {
                    if kind == FieldKind::Phone {
                        phone = Some(value.clone());
                    }
                    if !value.is_empty() {
                        fields.push((name, value));
                    }
                }
                self.problem = None;
                Step::Pay(Box::new(Payment {
                    rail,
                    fields,
                    phone,
                    remember: self.remember,
                    summary,
                }))
            }
            Err((i, why)) => {
                // A value the field page let through can only fail here if the
                // clock moved (an expiry) or the card changed under the code:
                // send the payer back to that page.
                self.problem = Some(self.problem_text(i, why));
                self.at = At::Field(i);
                Step::Show
            }
        }
    }

    /// Shows a message on the review page (a confirm that did not go through).
    pub fn fail_on_review(&mut self, text: String) {
        self.at = At::Review;
        self.problem = Some(text);
    }

    /// "Try again" after a payment that was not paid: a phone's review again,
    /// a card from its first page (a card is typed again, never kept).
    pub fn retry(&mut self) {
        self.problem = None;
        self.editing = false;
        let secret = self
            .current()
            .is_some_and(|m| m.fields.iter().any(|f| f.kind.is_secret()));
        if secret {
            self.clear_secrets();
            self.at = At::Field(0);
        } else {
            self.at = At::Review;
        }
    }

    /// "Use another method": the choice again, with nothing secret kept.
    pub fn other_method(&mut self) {
        self.problem = None;
        self.editing = false;
        self.clear_secrets();
        self.at = if self.single() {
            At::Review
        } else {
            At::Choose
        };
        if self.single() {
            self.retry();
        }
    }

    fn clear_secrets(&mut self) {
        let secret: Vec<bool> = self
            .current()
            .map(|m| m.fields.iter().map(|f| f.kind.is_secret()).collect())
            .unwrap_or_default();
        for (slot, s) in self.values.iter_mut().zip(secret) {
            if s {
                slot.clear();
            }
        }
    }

    /// Another method exists to choose.
    pub fn has_other_method(&self) -> bool {
        !self.single()
    }

    fn field_text(&self, def: &FieldDef, held: &str, i: usize) -> FieldView {
        let wire = def.kind.as_wire();
        let helper = self.helper_of(def.kind, i, held);
        let value = match def.kind {
            FieldKind::Phone => phone::format_national(&self.country_of(i), held),
            FieldKind::CardNumber => card::format(held, card::detect(held)),
            FieldKind::Expiry => {
                if held.len() > 2 {
                    format!("{}/{}", &held[..2], &held[2..])
                } else {
                    held.to_owned()
                }
            }
            FieldKind::Cvc => String::new(),
            FieldKind::Text | FieldKind::Email => held.to_owned(),
        };
        let (input, hint, max_len) = match def.kind {
            FieldKind::Phone => {
                let c = self.country_of(i);
                (
                    InputView::Phone {
                        region: c.region.to_owned(),
                        dial: c.dial_text(),
                        flag: FlagView::of(&c),
                        can_choose: self.can_choose_country(i),
                        button_label: self.words.text(
                            "countries.button",
                            &[
                                ("country", c.name(self.words.locale().french)),
                                ("dial", &c.dial_text()),
                            ],
                        ),
                    },
                    phone::format_national(&c, c.example),
                    c.national_len() + 16,
                )
            }
            FieldKind::CardNumber => (
                InputView::Card {
                    brand: card::detect(held).map(|b| BrandView {
                        code: b,
                        label: b.label(),
                        mark: b.mark(),
                    }),
                },
                def.hint.clone(),
                23,
            ),
            FieldKind::Expiry => {
                let month = held.get(..2).unwrap_or(held);
                let year = held.get(2..).unwrap_or("");
                let next = if month.len() < 2 { 0 } else { 1 };
                (
                    InputView::Cells {
                        cells: vec![
                            CellView {
                                text: month.to_owned(),
                                active: next == 0,
                            },
                            CellView {
                                text: year.to_owned(),
                                active: next == 1 && year.len() < 2,
                            },
                        ],
                        separator: Some("/"),
                        masked: false,
                    },
                    def.hint.clone(),
                    4,
                )
            }
            FieldKind::Cvc => {
                let n = self.code_len();
                let filled = held.len().min(n);
                (
                    InputView::Cells {
                        cells: (0..n)
                            .map(|k| CellView {
                                text: if k < filled {
                                    "•".into()
                                } else {
                                    String::new()
                                },
                                active: k == filled,
                            })
                            .collect(),
                        separator: None,
                        masked: true,
                    },
                    String::new(),
                    n,
                )
            }
            FieldKind::Text | FieldKind::Email => (InputView::Text, def.hint.clone(), 128),
        };
        FieldView {
            name: def.name.clone(),
            kind: wire,
            label: def.label.clone(),
            hint,
            value,
            max_len,
            error: self.problem.clone(),
            helper,
            input,
        }
    }

    /// The line under the field: the operator once the number is whole, the
    /// brand as it is recognised.
    fn helper_of(&self, kind: FieldKind, i: usize, held: &str) -> Option<Helper> {
        match kind {
            FieldKind::Phone => phone::is_mobile(&self.country_of(i), held).then(|| Helper {
                text: self
                    .current()
                    .map_or_else(String::new, |m| m.words.helper.clone()),
                ok: true,
            }),
            FieldKind::CardNumber => card::detect(held).map(|b| Helper {
                text: b.label().to_owned(),
                ok: fields::validate(FieldKind::CardNumber, held, true, 0).is_ok(),
            }),
            _ => None,
        }
    }

    fn page_texts(&self, m: &Method, i: usize) -> (String, String) {
        let def = &m.fields[i];
        let w = &self.words;
        let step = (m.fields.len() > 1).then(|| {
            w.text(
                "step",
                &[
                    ("index", &(i + 1).to_string()),
                    ("total", &m.fields.len().to_string()),
                ],
            )
        });
        let lead = |text: String| match &step {
            Some(s) => format!("{s}. {text}"),
            None => text,
        };
        match def.kind {
            FieldKind::Phone => (
                w.text("field.phone.title", &[("rail", &m.words.short)]),
                lead(w.text("field.phone.support", &[("operator", &m.words.operator)])),
            ),
            FieldKind::Cvc => {
                let key = if self.card_brand() == Some(Brand::Amex) {
                    "field.cvc.support_amex"
                } else {
                    "field.cvc.support"
                };
                (def.label.clone(), lead(w.text(key, &[])))
            }
            kind => {
                let key = format!("field.{}.support", kind.as_wire());
                (
                    def.label.clone(),
                    lead(w.find(&key, &[]).unwrap_or_default()),
                )
            }
        }
    }

    fn can_go_back(&self) -> bool {
        match self.at {
            At::Choose => false,
            At::Country(_) => true,
            _ if self.editing => true,
            _ => !self.at_first_page(),
        }
    }

    /// The rows of the review page.
    fn review_rows(&self, m: &Method, now: i64) -> Vec<ListRow> {
        let w = &self.words;
        let change = |target: String| Trailing::Change {
            label: w.text("change", &[]),
            target,
        };
        let mut rows = Vec::new();
        let values = self.canonical(now).unwrap_or_default();
        let card = m.fields.iter().any(|f| f.kind == FieldKind::CardNumber);
        if !card {
            rows.push(ListRow {
                tile: Some(m.view.tile.clone()),
                label: w.text("review.method", &[]),
                value: m.view.label.clone(),
                trailing: if self.single() {
                    Trailing::None
                } else {
                    change("method".into())
                },
            });
        }
        for (i, (def, value)) in m.fields.iter().zip(values).enumerate() {
            if value.is_empty() {
                continue;
            }
            let (glyph, label, shown) = match def.kind {
                FieldKind::Phone => (
                    "phone",
                    w.text("review.number", &[]),
                    fields::mask(def.kind, &value),
                ),
                FieldKind::CardNumber => {
                    ("card", w.text("review.method", &[]), self.card_text(&value))
                }
                FieldKind::Expiry => (
                    "calendar",
                    w.text("review.expires", &[]),
                    format!("{} / {}", &value[..2], &value[3..]),
                ),
                // The security code is never shown again.
                FieldKind::Cvc => continue,
                FieldKind::Text | FieldKind::Email => {
                    ("receipt", def.label.clone(), fields::mask(def.kind, &value))
                }
            };
            rows.push(ListRow {
                tile: Some(TileView::glyph(glyph)),
                label,
                value: shown,
                trailing: change(format!("field:{i}")),
            });
        }
        let phone = m.fields.iter().any(|f| f.kind == FieldKind::Phone);
        if self.memory && phone {
            rows.push(ListRow {
                tile: Some(TileView::glyph("bookmark")),
                label: w.text("review.next_time", &[]),
                value: w.text("memory.remember", &[]),
                trailing: Trailing::Switch {
                    checked: self.remember,
                    hint: w.text("memory.warning", &[]),
                },
            });
        }
        rows
    }

    fn countries_page(&self, i: usize) -> View {
        let Some(m) = self.current() else {
            return self.choose_view();
        };
        let french = self.words.locale().french;
        let query = self.country_query.trim().to_lowercase();
        let selected = self.country_of(i);
        let countries: Vec<CountryRow> = m
            .countries
            .iter()
            .filter(|c| {
                query.is_empty()
                    || c.name(french).to_lowercase().contains(&query)
                    || c.name_en.to_lowercase().contains(&query)
                    || c.dial.contains(query.trim_start_matches('+'))
                    || c.region.eq_ignore_ascii_case(&query)
            })
            .map(|c| CountryRow {
                region: c.region.to_owned(),
                name: c.name(french).to_owned(),
                dial: c.dial_text(),
                flag: FlagView::of(c),
                selected: c.region == selected.region,
            })
            .collect();
        View::Country(Box::new(CountryPage {
            chrome: self.chrome.clone(),
            title: self.words.text("countries.title", &[]),
            support: self
                .words
                .text("countries.support", &[("rail", &m.view.label)]),
            search_label: self.words.text("countries.search", &[]),
            query: self.country_query.clone(),
            none_text: countries
                .is_empty()
                .then(|| self.words.text("countries.none", &[])),
            countries,
        }))
    }

    fn choose_view(&self) -> View {
        View::ChooseMethod(Box::new(ChooseMethodPage {
            chrome: self.chrome.clone(),
            title: self.legend.clone(),
            methods: self.methods.iter().map(|m| m.view.clone()).collect(),
            unsupported: self.unsupported.clone(),
            none_text: self.none_text.clone(),
        }))
    }

    /// The view to draw now.
    pub fn view(&self, now: i64) -> View {
        match (self.at, self.current()) {
            (At::Field(i), Some(m)) => {
                let def = &m.fields[i];
                let held = self.values.get(i).map_or("", String::as_str);
                let (title, support) = self.page_texts(m, i);
                View::Field(Box::new(FieldPage {
                    chrome: self.chrome.clone(),
                    back: self.can_go_back(),
                    method: m.view.clone(),
                    index: i + 1,
                    total: m.fields.len(),
                    title,
                    support,
                    field: self.field_text(def, held, i),
                    next_label: self.words.text("next", &[]),
                }))
            }
            (At::Country(i), Some(_)) => self.countries_page(i),
            (At::Review, Some(m)) => View::Review(Box::new(ReviewPage {
                chrome: self.chrome.clone(),
                back: self.can_go_back(),
                title: self.words.text("review.title", &[]),
                rows: self.review_rows(m, now),
                problem: self.problem.clone(),
                pay_label: self.pay_label.clone(),
            })),
            _ => self.choose_view(),
        }
    }

    /// The selected method's code, if one is chosen.
    pub fn selected_code(&self) -> Option<&str> {
        self.current().map(|m| m.view.code.as_str())
    }

    /// Whether the payer is on the first page (a Back there leaves).
    pub fn at_first_page(&self) -> bool {
        match self.at {
            At::Choose => true,
            At::Field(0) => self.single(),
            At::Review => self.single() && self.review_is_first(),
            At::Field(_) | At::Country(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;
    use crate::model::Field;
    use crate::phone::{CAMEROON, Flag};

    /// 2026-12-16.
    const NOW: i64 = 1_797_379_200;

    /// A second country, to prove the country page and the formats are data.
    /// Not a country vpay charges.
    const DEMO: Country = Country {
        region: "ZZ",
        dial: "999",
        name_en: "Demoland",
        name_fr: "Démoland",
        groups: &[3, 3, 4],
        mobile_prefixes: &["8"],
        example: "8031234567",
        flag: Flag {
            layout: Layout::Rows,
            colors: &["#000000", "#ffffff"],
            weights: &[1, 1],
            star: false,
        },
    };
    static TWO_COUNTRIES: [Country; 2] = [CAMEROON, DEMO];

    fn field(kind: &str, name: &str) -> Field {
        Field {
            kind: kind.into(),
            name: name.into(),
            label_key: None,
            required: true,
        }
    }

    fn rail(code: &str, fields: Vec<Field>) -> Rail {
        Rail {
            code: code.into(),
            flow: "push".into(),
            display_name: None,
            fields,
            icon_url: Some(format!("https://api.example/icons/{code}.png")),
            countries: Vec::new(),
            ussd: None,
        }
    }

    fn setup<'a>(rails: &'a [Rail], remembered: BTreeMap<String, String>) -> WizardSetup<'a> {
        WizardSetup {
            words: Words::new(Locale::parse(None), BTreeMap::new()),
            amount_text: "XAF 12\u{a0}000".into(),
            chrome: Chrome {
                merchant: "Acme".into(),
                initial: "A".into(),
                item: Some("Two coffees".into()),
                amount_text: "XAF 12\u{a0}000".into(),
                accent: None,
                logo_base64: None,
                back_label: "Back".into(),
                close_label: "Close".into(),
            },
            memory: true,
            has_record: !remembered.is_empty(),
            remembered,
            registry: crate::phone::COUNTRIES,
            supported: rails,
            unsupported: &[],
        }
    }

    fn two() -> Vec<Rail> {
        vec![
            rail("mtn_momo", vec![field("phone", "msisdn")]),
            rail(
                "card",
                vec![
                    field("card_number", "number"),
                    field("expiry", "expiry"),
                    field("cvc", "cvc"),
                ],
            ),
        ]
    }

    fn json(w: &Wizard) -> serde_json::Value {
        serde_json::to_value(w.view(NOW)).unwrap()
    }

    fn set(w: &mut Wizard, v: &str) {
        assert_eq!(
            w.handle(Input::SetField { value: v.into() }, NOW),
            Step::Show
        );
    }

    fn choose(w: &mut Wizard, code: &str) {
        w.handle(Input::SelectMethod { code: code.into() }, NOW);
    }

    #[test]
    fn it_opens_on_the_choice_with_a_tile_and_a_line_for_every_method() {
        let rails = two();
        let w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["kind"], "chooseMethod");
        assert_eq!(p["title"], "How do you want to pay?");
        let mtn = &p["methods"][0];
        assert_eq!(mtn["code"], "mtn_momo");
        assert_eq!(mtn["subtitle"], "Pay from your MoMo number");
        assert_eq!(mtn["tile"]["text"], "MTN");
        assert_eq!(mtn["tile"]["background"], "#ffcb05");
        assert_eq!(mtn["tile"]["foreground"], "#111111");
        assert_eq!(
            mtn["tile"]["iconUrl"],
            "https://api.example/icons/mtn_momo.png"
        );
        assert_eq!(p["methods"][1]["subtitle"], "Visa or Mastercard");
        assert_eq!(p["methods"][1]["tile"]["glyph"], "card");
        assert_eq!(p["chrome"]["merchant"], "Acme");
        assert_eq!(p["chrome"]["initial"], "A");
        assert_eq!(p["chrome"]["item"], "Two coffees");
        assert!(p["chrome"].get("testModeText").is_none(), "no test notice");
        assert_eq!(p["noneText"], serde_json::Value::Null);
    }

    #[test]
    fn orange_has_its_own_tile() {
        let rails = vec![
            rail("orange_money", vec![field("phone", "msisdn")]),
            rail("other", vec![field("phone", "msisdn")]),
        ];
        let w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["methods"][0]["tile"]["text"], "orange");
        assert_eq!(p["methods"][0]["tile"]["background"], "#ff7900");
        assert_eq!(
            p["methods"][1]["tile"]["text"], "O",
            "any other rail: its initial"
        );
    }

    /// What an older server sends: no `icon_url` at all.
    fn bare(code: &str) -> Rail {
        Rail {
            icon_url: None,
            ..rail(code, vec![field("phone", "msisdn")])
        }
    }

    #[test]
    fn the_wallet_types_of_an_older_server_get_the_brand_tiles_without_an_icon() {
        let rails = vec![bare("mtn_wallet"), bare("orange_wallet"), bare("notchpay")];
        let w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        let mtn = &p["methods"][0];
        assert_eq!(mtn["label"], "MTN Mobile Money");
        assert_eq!(mtn["subtitle"], "Pay from your MoMo number");
        assert_eq!(mtn["tile"]["text"], "MTN");
        assert_eq!(mtn["tile"]["background"], "#ffcb05");
        assert_eq!(mtn["tile"]["foreground"], "#111111");
        assert_eq!(mtn["tile"]["iconUrl"], serde_json::Value::Null);
        let orange = &p["methods"][1];
        assert_eq!(orange["label"], "Orange Money");
        assert_eq!(orange["tile"]["text"], "orange");
        assert_eq!(orange["tile"]["background"], "#ff7900");
        assert_eq!(orange["tile"]["foreground"], "#111111");
        let other = &p["methods"][2];
        assert_eq!(
            other["tile"]["text"], "N",
            "an unknown rail keeps its letter"
        );
        assert_eq!(other["tile"]["background"], serde_json::Value::Null);
    }

    #[test]
    fn a_wallet_type_asks_for_the_number_in_its_brand_words() {
        let rails = vec![bare("mtn_wallet"), bare("orange_wallet")];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "orange_wallet");
        set(&mut w, "699123456");
        assert_eq!(
            json(&w)["field"]["helper"]["text"],
            "An Orange number",
            "the helper of the brand, not the generic one"
        );
    }

    #[test]
    fn a_rail_with_an_icon_keeps_its_brand_tile_for_when_the_image_fails() {
        let rails = vec![
            rail("mtn_wallet", vec![field("phone", "msisdn")]),
            bare("x"),
        ];
        let w = Wizard::new(setup(&rails, BTreeMap::new()));
        let tile = &json(&w)["methods"][0]["tile"];
        assert_eq!(tile["iconUrl"], "https://api.example/icons/mtn_wallet.png");
        assert_eq!(tile["text"], "MTN");
        assert_eq!(tile["background"], "#ffcb05");
    }

    #[test]
    fn a_single_method_skips_the_choice_and_has_no_back() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert_eq!(p["back"], false);
        assert!(w.at_first_page());
        assert_eq!(w.handle(Input::Back, NOW), Step::Leave);
    }

    #[test]
    fn the_phone_page_is_one_field_formatted_as_it_is_typed() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["title"], "Your MTN MoMo number");
        assert_eq!(p["support"], "MTN sends the payment request to this phone.");
        assert_eq!(p["field"]["hint"], "6 71 23 45 67");
        assert_eq!(p["field"]["input"]["style"], "phone");
        assert_eq!(p["field"]["input"]["dial"], "+237");
        assert_eq!(p["field"]["input"]["region"], "CM");
        assert_eq!(
            p["field"]["input"]["canChoose"], false,
            "one country: no country page"
        );
        assert_eq!(p["field"]["input"]["flag"]["star"], true);
        for (typed, shown) in [
            ("6", "6"),
            ("67012", "6 70 12"),
            ("6 70 12 34 00", "6 70 12 34 00"),
        ] {
            set(&mut w, typed);
            assert_eq!(json(&w)["field"]["value"], shown, "{typed}");
        }
        let p = json(&w);
        assert_eq!(p["field"]["helper"]["text"], "An MTN number");
        assert_eq!(p["field"]["helper"]["ok"], true);
        set(&mut w, "6701");
        assert_eq!(json(&w)["field"]["helper"], serde_json::Value::Null);
        set(&mut w, "+237 670 123 400 99");
        assert_eq!(
            json(&w)["field"]["value"],
            "6 70 12 34 00",
            "the code and extra digits are dropped"
        );
    }

    #[test]
    fn one_country_never_opens_the_country_page() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(Input::OpenCountries, NOW);
        assert_eq!(json(&w)["kind"], "field");
    }

    #[test]
    fn several_countries_open_a_searchable_page_and_a_pick_reformats_the_number() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut s = setup(&rails, BTreeMap::new());
        s.registry = &TWO_COUNTRIES;
        let mut w = Wizard::new(s);
        assert_eq!(json(&w)["field"]["input"]["canChoose"], true);
        set(&mut w, "8031234567");
        assert_eq!(
            json(&w)["field"]["value"],
            "8 03 12 34 56",
            "Cameroon grouping and length"
        );
        w.handle(Input::OpenCountries, NOW);
        let p = json(&w);
        assert_eq!(p["kind"], "country");
        assert_eq!(p["title"], "Country");
        assert_eq!(p["support"], "Where MTN Mobile Money works.");
        assert_eq!(p["countries"].as_array().unwrap().len(), 2);
        assert_eq!(p["countries"][0]["name"], "Cameroon");
        assert_eq!(p["countries"][0]["dial"], "+237");
        assert_eq!(p["countries"][0]["selected"], true);
        w.handle(
            Input::SearchCountries {
                query: "demo".into(),
            },
            NOW,
        );
        let p = json(&w);
        assert_eq!(p["countries"].as_array().unwrap().len(), 1);
        assert_eq!(p["countries"][0]["region"], "ZZ");
        w.handle(
            Input::SearchCountries {
                query: "nowhere".into(),
            },
            NOW,
        );
        assert_eq!(json(&w)["noneText"], "No country matches.");
        w.handle(
            Input::PickCountry {
                region: "ZZ".into(),
            },
            NOW,
        );
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert_eq!(p["field"]["input"]["region"], "ZZ");
        assert_eq!(p["field"]["input"]["dial"], "+999");
        assert_eq!(
            p["field"]["value"], "803 123 456",
            "the digits stay, the grouping is the new country's"
        );
        assert_eq!(p["field"]["hint"], "803 123 4567");
    }

    #[test]
    fn a_rail_names_its_countries_and_an_unknown_one_is_ignored() {
        let mut r = rail("mtn_momo", vec![field("phone", "msisdn")]);
        r.countries = vec!["ZZ".into(), "XX".into()];
        let rails = vec![r];
        let mut s = setup(&rails, BTreeMap::new());
        s.registry = &TWO_COUNTRIES;
        let w = Wizard::new(s);
        let p = json(&w);
        assert_eq!(p["field"]["input"]["region"], "ZZ");
        assert_eq!(p["field"]["input"]["canChoose"], false);
    }

    #[test]
    fn a_card_number_is_one_field_grouped_by_its_brand() {
        let rails = vec![rail(
            "card",
            vec![
                field("card_number", "number"),
                field("expiry", "e"),
                field("cvc", "c"),
            ],
        )];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["title"], "Card number");
        assert_eq!(p["support"], "Step 1 of 3. The digits on the front.");
        assert_eq!(p["field"]["input"]["style"], "card");
        assert_eq!(p["field"]["input"]["brand"], serde_json::Value::Null);
        set(&mut w, "4242");
        let p = json(&w);
        assert_eq!(p["field"]["input"]["brand"]["mark"], "VISA");
        assert_eq!(p["field"]["helper"]["text"], "Visa");
        assert_eq!(p["field"]["helper"]["ok"], false, "not a whole number yet");
        set(&mut w, "4242424242424242");
        let p = json(&w);
        assert_eq!(p["field"]["value"], "4242 4242 4242 4242");
        assert_eq!(p["field"]["helper"]["ok"], true);
        set(&mut w, "3782 822463 10005");
        let p = json(&w);
        assert_eq!(p["field"]["value"], "3782 822463 10005");
        assert_eq!(p["field"]["input"]["brand"]["code"], "amex");
        set(&mut w, "55555555555544449999");
        assert_eq!(
            json(&w)["field"]["value"],
            "5555 5555 5555 4444",
            "cut at the brand's length"
        );
    }

    #[test]
    fn the_expiry_is_two_cells_and_the_code_one_masked_cell_per_digit() {
        let rails = vec![rail(
            "card",
            vec![
                field("card_number", "number"),
                field("expiry", "e"),
                field("cvc", "c"),
            ],
        )];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        set(&mut w, "4242424242424242");
        w.handle(Input::Next, NOW);
        let p = json(&w);
        assert_eq!(p["title"], "Expiry date");
        assert_eq!(p["support"], "Step 2 of 3. The month and year on the card.");
        assert_eq!(p["field"]["input"]["style"], "cells");
        assert_eq!(p["field"]["input"]["separator"], "/");
        assert_eq!(p["field"]["input"]["cells"][0]["active"], true);
        set(&mut w, "082");
        let cells = json(&w)["field"]["input"]["cells"].clone();
        assert_eq!(cells[0]["text"], "08");
        assert_eq!(cells[1]["text"], "2");
        assert_eq!(cells[1]["active"], true);
        set(&mut w, "0829");
        let p = json(&w);
        assert_eq!(p["field"]["input"]["cells"][1]["text"], "29");
        assert_eq!(p["field"]["input"]["cells"][1]["active"], false);
        w.handle(Input::Next, NOW);
        let p = json(&w);
        assert_eq!(p["title"], "Security code");
        assert_eq!(p["field"]["input"]["masked"], true);
        assert_eq!(p["field"]["input"]["cells"].as_array().unwrap().len(), 3);
        assert!(
            p["support"]
                .as_str()
                .unwrap()
                .starts_with("Step 3 of 3. The 3 digits on the back")
        );
        set(&mut w, "12");
        let p = json(&w);
        assert_eq!(p["field"]["input"]["cells"][0]["text"], "•");
        assert_eq!(p["field"]["input"]["cells"][2]["text"], "");
        assert_eq!(p["field"]["input"]["cells"][2]["active"], true);
        assert_eq!(p["field"]["value"], "", "a security code is never put back");
        assert!(!p.to_string().contains("\"12\""));
    }

    #[test]
    fn an_amex_has_four_code_cells() {
        let rails = vec![rail(
            "card",
            vec![
                field("card_number", "number"),
                field("expiry", "e"),
                field("cvc", "c"),
            ],
        )];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        set(&mut w, "378282246310005");
        w.handle(Input::Next, NOW);
        set(&mut w, "0829");
        w.handle(Input::Next, NOW);
        let p = json(&w);
        assert_eq!(p["field"]["input"]["cells"].as_array().unwrap().len(), 4);
        assert_eq!(
            p["support"],
            "Step 3 of 3. The 4 digits on the front, above the card number."
        );
        set(&mut w, "123");
        w.handle(Input::Next, NOW);
        assert_eq!(
            json(&w)["kind"],
            "field",
            "three digits are not an Amex code"
        );
        set(&mut w, "1234");
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["kind"], "review");
    }

    #[test]
    fn choosing_a_method_opens_its_first_field_page_one_of_n() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "card");
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert_eq!(p["index"], 1);
        assert_eq!(p["total"], 3);
        assert_eq!(p["field"]["kind"], "card_number");
        assert_eq!(p["back"], true, "the choice is behind it");
        assert_eq!(w.selected_code(), Some("card"));
    }

    #[test]
    fn an_unknown_method_is_ignored() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "nope");
        assert_eq!(json(&w)["kind"], "chooseMethod");
    }

    #[test]
    fn a_method_with_no_fields_goes_straight_to_the_review() {
        let rails = vec![
            rail("free", vec![]),
            rail("mtn_momo", vec![field("phone", "m")]),
        ];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "free");
        assert_eq!(json(&w)["kind"], "review");
        assert_eq!(w.handle(Input::Back, NOW), Step::Show);
        assert_eq!(json(&w)["kind"], "chooseMethod");
    }

    #[test]
    fn next_validates_the_field_and_stays_with_an_error() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        set(&mut w, "5712");
        assert_eq!(w.handle(Input::Next, NOW), Step::Show);
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert_eq!(
            p["field"]["error"],
            "Enter a mobile number from Cameroon, like 6 71 23 45 67."
        );
        set(&mut w, "671234567");
        assert_eq!(
            json(&w)["field"]["error"],
            serde_json::Value::Null,
            "typing clears it"
        );
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["kind"], "review");
    }

    #[test]
    fn an_empty_required_field_says_it_is_required() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["field"]["error"], "This field is required.");
    }

    #[test]
    fn the_mobile_money_review_lists_the_method_the_number_and_the_switch() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "mtn_momo");
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        let p = json(&w);
        assert_eq!(p["kind"], "review");
        assert_eq!(p["title"], "Check and pay");
        assert_eq!(p["payLabel"], "Pay XAF 12\u{a0}000");
        let rows = p["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["label"], "Pay with");
        assert_eq!(rows[0]["value"], "MTN Mobile Money");
        assert_eq!(rows[0]["trailing"]["kind"], "change");
        assert_eq!(rows[0]["trailing"]["target"], "method");
        assert_eq!(rows[1]["label"], "From the number");
        assert_eq!(
            rows[1]["value"], "+237 6 70 12 34 00",
            "the payer's own number, whole"
        );
        assert_eq!(rows[1]["trailing"]["target"], "field:0");
        assert_eq!(rows[2]["label"], "Next time");
        assert_eq!(rows[2]["value"], "Remember this number");
        assert_eq!(rows[2]["trailing"]["kind"], "switch");
        assert_eq!(rows[2]["trailing"]["checked"], false);
        w.handle(Input::SetRemember { remember: true }, NOW);
        assert_eq!(json(&w)["rows"][2]["trailing"]["checked"], true);
    }

    #[test]
    fn remember_is_a_switch_on_the_review_and_never_on_the_number_page() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let w = Wizard::new(setup(&rails, BTreeMap::new()));
        assert!(!json(&w).to_string().contains("Remember"));
    }

    #[test]
    fn change_goes_to_that_page_and_continue_comes_back_to_the_review() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "mtn_momo");
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        w.handle(
            Input::Change {
                target: "field:0".into(),
            },
            NOW,
        );
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert_eq!(p["back"], true);
        assert_eq!(
            p["field"]["value"], "6 70 12 34 00",
            "what was typed is there to change"
        );
        set(&mut w, "671111111");
        w.handle(Input::Next, NOW);
        let p = json(&w);
        assert_eq!(p["kind"], "review");
        assert_eq!(p["rows"][1]["value"], "+237 6 71 11 11 11");
        w.handle(
            Input::Change {
                target: "field:0".into(),
            },
            NOW,
        );
        w.handle(Input::Back, NOW);
        assert_eq!(
            json(&w)["kind"],
            "review",
            "Back from a change is the review"
        );
        w.handle(
            Input::Change {
                target: "method".into(),
            },
            NOW,
        );
        assert_eq!(json(&w)["kind"], "chooseMethod");
    }

    #[test]
    fn a_card_review_shows_the_brand_and_last_four_and_the_expiry_but_never_the_code() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "card");
        for typed in ["4242424242424242", "0829", "123"] {
            set(&mut w, typed);
            w.handle(Input::Next, NOW);
        }
        let p = json(&w);
        assert_eq!(p["kind"], "review");
        let rows = p["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "no remember switch on a card");
        assert_eq!(rows[0]["label"], "Pay with");
        assert_eq!(rows[0]["value"], "Visa ···· 4242");
        assert_eq!(rows[0]["trailing"]["target"], "field:0");
        assert_eq!(rows[1]["label"], "Expires");
        assert_eq!(rows[1]["value"], "08 / 29");
        let text = p.to_string();
        assert!(!text.contains("4242424242424242") && !text.contains("123"));
    }

    #[test]
    fn going_back_to_a_card_detail_clears_it_so_it_is_typed_again() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "card");
        set(&mut w, "4242424242424242");
        w.handle(Input::Next, NOW);
        w.handle(Input::Back, NOW);
        let p = json(&w);
        assert_eq!(p["field"]["kind"], "card_number");
        assert_eq!(p["field"]["value"], "");
    }

    #[test]
    fn back_walks_the_pages_in_reverse_and_leaves_from_the_choice() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "mtn_momo");
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        assert_eq!(w.handle(Input::Back, NOW), Step::Show);
        assert_eq!(json(&w)["kind"], "field");
        assert_eq!(w.handle(Input::Back, NOW), Step::Show);
        assert_eq!(json(&w)["kind"], "chooseMethod");
        assert_eq!(json(&w)["chrome"]["backLabel"], "Back");
        assert_eq!(w.handle(Input::Back, NOW), Step::Leave);
    }

    #[test]
    fn cancel_and_close_leave_from_every_page() {
        let rails = two();
        for input in [Input::Cancel, Input::Close] {
            let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
            assert_eq!(w.handle(input.clone(), NOW), Step::Leave);
            choose(&mut w, "mtn_momo");
            assert_eq!(w.handle(input, NOW), Step::Leave);
        }
    }

    #[test]
    fn pay_only_works_on_the_review_page() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        assert_eq!(w.handle(Input::Pay, NOW), Step::Show);
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        match w.handle(Input::Pay, NOW) {
            Step::Pay(p) => {
                assert_eq!(p.rail, "mtn_momo");
                assert_eq!(
                    p.fields,
                    vec![("msisdn".to_owned(), "237670123400".to_owned())]
                );
                assert_eq!(p.phone.as_deref(), Some("237670123400"));
                assert_eq!(p.summary.phone.as_deref(), Some("+237 6 70 12 34 00"));
                assert_eq!(p.summary.operator, "MTN");
                assert_eq!(p.summary.wallet, "MoMo");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_confirm_problem_shows_on_the_review() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        w.fail_on_review("vpay could not be reached.".into());
        let p = json(&w);
        assert_eq!(p["kind"], "review");
        assert_eq!(p["problem"], "vpay could not be reached.");
    }

    #[test]
    fn a_remembered_number_prefills_its_rail_and_the_switch_starts_on() {
        let rails = two();
        let mut remembered = BTreeMap::new();
        remembered.insert("mtn_momo".to_owned(), "237670123400".to_owned());
        let mut w = Wizard::new(setup(&rails, remembered));
        choose(&mut w, "mtn_momo");
        assert_eq!(json(&w)["field"]["value"], "6 70 12 34 00");
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["rows"][2]["trailing"]["checked"], true);
        w.handle(Input::SetRemember { remember: false }, NOW);
        assert_eq!(json(&w)["rows"][2]["trailing"]["checked"], false);
    }

    #[test]
    fn without_page_memory_there_is_no_switch() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut s = setup(&rails, BTreeMap::new());
        s.memory = false;
        let mut w = Wizard::new(s);
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["rows"].as_array().unwrap().len(), 2);
        w.handle(Input::SetRemember { remember: true }, NOW);
        match w.handle(Input::Pay, NOW) {
            Step::Pay(p) => assert!(!p.remember),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn no_method_this_sheet_can_take_says_so() {
        let w = Wizard::new(setup(&[], BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["kind"], "chooseMethod");
        assert_eq!(
            p["noneText"],
            "This payment offers no payment method this sheet can take."
        );
    }

    #[test]
    fn try_again_returns_a_phone_to_its_review_and_a_card_to_its_first_page() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        choose(&mut w, "mtn_momo");
        set(&mut w, "670123400");
        w.handle(Input::Next, NOW);
        w.retry();
        assert_eq!(json(&w)["kind"], "review");
        w.other_method();
        assert_eq!(json(&w)["kind"], "chooseMethod");
        choose(&mut w, "card");
        for typed in ["4242424242424242", "0829", "123"] {
            set(&mut w, typed);
            w.handle(Input::Next, NOW);
        }
        w.retry();
        let p = json(&w);
        assert_eq!(p["field"]["kind"], "card_number");
        assert_eq!(p["field"]["value"], "", "a card is typed again, never kept");
        assert!(w.has_other_method());
    }

    #[test]
    fn what_the_payer_typed_never_reaches_a_debug_print() {
        let i = Input::SetField {
            value: "4242424242424242".into(),
        };
        assert!(!format!("{i:?}").contains("4242"));
        let q = Input::SearchCountries {
            query: "secret".into(),
        };
        assert!(!format!("{q:?}").contains("secret"));
    }
}
