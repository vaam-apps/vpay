//! The paged form, as a pure state machine: which page the payer is on, what
//! each page shows, and what each tap does. It never touches the network, the
//! clock or the store (the caller hands in `now` and the remembered numbers),
//! so every transition is a unit test.
//!
//! Pages: choose a method, then one page per field of that method, then a
//! review. The waiting and the result pages belong to `flow.rs`, which owns the
//! network.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::fields::{self, FieldKind, Invalid};
use crate::flow::View;
use crate::i18n::Words;
use crate::model::Rail;

/// What the payer did.
#[derive(Clone, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Input {
    /// A method card was tapped.
    SelectMethod { code: String },
    /// The field page's text changed. Held, not echoed: no view is drawn.
    SetField { value: String },
    /// The "remember this number" box was toggled.
    SetRemember { remember: bool },
    /// Next, on a field page. The core validates the value first.
    Next,
    /// Back one page.
    Back,
    /// Pay, on the review page.
    Pay,
    /// Cancel, anywhere before the result page.
    Cancel,
    /// Close, swipe or the system back gesture at the first page.
    Close,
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
            Self::Next => f.write_str("Next"),
            Self::Back => f.write_str("Back"),
            Self::Pay => f.write_str("Pay"),
            Self::Cancel => f.write_str("Cancel"),
            Self::Close => f.write_str("Close"),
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodView {
    pub code: String,
    pub label: String,
    pub icon_url: Option<String>,
    pub kind: MethodKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldView {
    pub name: String,
    /// `phone`, `text`, `email`, `card_number`, `expiry` or `cvc`.
    pub kind: &'static str,
    pub label: String,
    pub hint: String,
    /// A fixed prefix shown before the input (`+237`).
    pub prefix: Option<String>,
    pub value: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RememberView {
    pub label: String,
    pub warning: String,
    pub checked: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewLine {
    pub label: String,
    pub value: String,
}

/// What every page of the form shares: the wording and the deployment's look.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chrome {
    pub title: String,
    pub amount_text: String,
    pub description: Option<String>,
    pub test_mode_text: Option<String>,
    pub support_text: Option<String>,
    /// `#rrggbb` from the deployment's `primary_color`.
    pub accent: Option<String>,
    /// PNG or JPEG bytes of the deployment's logo, base64.
    pub logo_base64: Option<String>,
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
    #[serde(flatten)]
    pub chrome: Chrome,
    pub legend: String,
    pub methods: Vec<MethodView>,
    pub unsupported: Vec<UnsupportedMethodView>,
    pub none_text: Option<String>,
    pub close_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldPage {
    #[serde(flatten)]
    pub chrome: Chrome,
    pub method: MethodView,
    /// 1-based.
    pub index: usize,
    pub total: usize,
    pub step_text: String,
    pub field: FieldView,
    pub remember: Option<RememberView>,
    pub next_label: String,
    pub back_label: String,
    pub cancel_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPage {
    #[serde(flatten)]
    pub chrome: Chrome,
    pub method: MethodView,
    pub review_title: String,
    pub lines: Vec<ReviewLine>,
    pub remember: Option<RememberView>,
    pub problem: Option<String>,
    pub pay_label: String,
    pub back_label: String,
    pub cancel_label: String,
}

/// A field the selected method asks for.
#[derive(Debug, Clone)]
struct FieldDef {
    name: String,
    kind: FieldKind,
    label: String,
    hint: String,
    prefix: Option<String>,
    required: bool,
}

#[derive(Debug, Clone)]
struct Method {
    view: MethodView,
    fields: Vec<FieldDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    Choose,
    Field(usize),
    Review,
}

/// What the caller does after a tap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Draw the wizard's current page.
    Show,
    /// Held, nothing to redraw: the host already shows what was typed or ticked.
    Quiet,
    /// Send the confirm call.
    Pay(Payment),
    /// The payer left.
    Leave,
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
    values: Vec<String>,
    /// The field page's error, or the review page's problem.
    problem: Option<String>,
    remember: bool,
    memory: bool,
    /// Canonical numbers remembered per rail code, when the deployment allows.
    remembered: BTreeMap<String, String>,
    words: Words,
    pay_label: String,
    amount_text: String,
    merchant: Option<String>,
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
    pub merchant: Option<String>,
    pub chrome: Chrome,
    /// `page_memory` is on.
    pub memory: bool,
    /// Whether a remembered record exists, for the box's first state.
    pub has_record: bool,
    /// Canonical remembered numbers by rail code.
    pub remembered: BTreeMap<String, String>,
    pub supported: &'a [Rail],
    pub unsupported: &'a [(Rail, crate::rails::Unsupported)],
}

impl Wizard {
    pub fn new(setup: WizardSetup<'_>) -> Self {
        let w = &setup.words;
        let methods: Vec<Method> = setup
            .supported
            .iter()
            .map(|r| {
                let label = w.rail_label(&r.code, r.display_name.as_ref().map(|d| (&d.en, &d.fr)));
                let fields = r
                    .fields
                    .iter()
                    .map(|f| {
                        let kind = FieldKind::parse(&f.kind);
                        let wire = kind.as_wire();
                        let (label_key, hint, prefix) = match kind {
                            FieldKind::Phone => (
                                f.label_key.clone().unwrap_or_else(|| "msisdn.label".into()),
                                w.text("msisdn.hint", &[]),
                                Some(w.text("msisdn.prefix", &[])),
                            ),
                            _ => (
                                f.label_key
                                    .clone()
                                    .unwrap_or_else(|| format!("field.{wire}.label")),
                                w.text(&format!("field.{wire}.hint"), &[]),
                                None,
                            ),
                        };
                        let mut label = w.text(&label_key, &[]);
                        if label == label_key {
                            label = w.text(&format!("field.{wire}.label"), &[]);
                        }
                        // An unknown hint key answers itself: show nothing instead.
                        let hint = if hint.starts_with("field.") {
                            String::new()
                        } else {
                            hint
                        };
                        FieldDef {
                            name: f.name.clone(),
                            kind,
                            label,
                            hint,
                            prefix,
                            required: f.required,
                        }
                    })
                    .collect();
                Method {
                    view: MethodView {
                        code: r.code.clone(),
                        label,
                        icon_url: r.icon_url.clone(),
                        kind: method_kind(r),
                    },
                    fields,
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
            problem: None,
            remember: setup.memory && setup.has_record,
            memory: setup.memory,
            remembered: setup.remembered,
            words: setup.words,
            amount_text: setup.amount_text,
            merchant: setup.merchant,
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
        let method = &self.methods[index];
        let values: Vec<String> = method
            .fields
            .iter()
            .map(|f| {
                if f.kind == FieldKind::Phone {
                    self.remembered
                        .get(&method.view.code)
                        .map(|m| crate::msisdn::display(m))
                        .unwrap_or_default()
                } else {
                    String::new()
                }
            })
            .collect();
        self.at = if method.fields.is_empty() {
            At::Review
        } else {
            At::Field(0)
        };
        self.values = values;
    }

    fn current(&self) -> Option<&Method> {
        self.selected.and_then(|i| self.methods.get(i))
    }

    /// The canonical values of every field of the selected method, or the page
    /// of the first one that is refused.
    fn canonical(&self, now: i64) -> Result<Vec<String>, (usize, Invalid)> {
        let Some(m) = self.current() else {
            return Ok(Vec::new());
        };
        m.fields
            .iter()
            .enumerate()
            .map(|(i, f)| {
                fields::validate(
                    f.kind,
                    self.values.get(i).map_or("", String::as_str),
                    f.required,
                    now,
                )
                .map_err(|e| (i, e))
            })
            .collect()
    }

    fn problem_text(&self, kind: FieldKind, why: Invalid) -> String {
        match why {
            Invalid::Required => self.words.text("field.required", &[]),
            Invalid::Format => self.words.text(kind.invalid_key(), &[]),
        }
    }

    /// Applies one tap. `now` is the unix time, for the expiry check.
    pub fn handle(&mut self, input: Input, now: i64) -> Step {
        match input {
            Input::Close | Input::Cancel => Step::Leave,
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
                    && let Some(slot) = self.values.get_mut(i)
                {
                    *slot = value;
                    self.problem = None;
                }
                Step::Quiet
            }
            Input::SetRemember { remember } => {
                if self.memory {
                    self.remember = remember;
                }
                Step::Quiet
            }
            Input::Next => match self.at {
                At::Field(i) => {
                    let Some(m) = self.current() else {
                        return Step::Show;
                    };
                    let (kind, required, count) =
                        (m.fields[i].kind, m.fields[i].required, m.fields.len());
                    let raw = self.values.get(i).map_or("", String::as_str);
                    match fields::validate(kind, raw, required, now) {
                        Ok(_) => {
                            self.problem = None;
                            self.at = if i + 1 < count {
                                At::Field(i + 1)
                            } else {
                                At::Review
                            };
                        }
                        Err(why) => self.problem = Some(self.problem_text(kind, why)),
                    }
                    Step::Show
                }
                At::Review => self.pay(now),
                At::Choose => Step::Show,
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

    fn pay(&mut self, now: i64) -> Step {
        let Some(m) = self.current() else {
            return Step::Show;
        };
        let rail = m.view.code.clone();
        let defs: Vec<(String, FieldKind)> =
            m.fields.iter().map(|f| (f.name.clone(), f.kind)).collect();
        match self.canonical(now) {
            Ok(values) => {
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
                Step::Pay(Payment {
                    rail,
                    fields,
                    phone,
                    remember: self.remember,
                })
            }
            Err((i, why)) => {
                // A value the field page let through can only fail here if the
                // clock moved (an expiry): send the payer back to that page.
                self.problem = Some(self.problem_text(defs[i].1, why));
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

    pub fn remember_view(&self) -> Option<RememberView> {
        // Only a method that takes a phone number can have one remembered.
        let phone = self
            .current()
            .is_some_and(|m| m.fields.iter().any(|f| f.kind == FieldKind::Phone));
        (self.memory && phone).then(|| RememberView {
            label: self.words.text("memory.remember", &[]),
            warning: self.words.text("memory.warning", &[]),
            checked: self.remember,
        })
    }

    /// The view to draw now.
    pub fn view(&self, now: i64) -> View {
        let chrome = self.chrome.clone();
        match (self.at, self.current()) {
            (At::Field(i), Some(m)) => {
                let def = &m.fields[i];
                View::Field(Box::new(FieldPage {
                    chrome,
                    method: m.view.clone(),
                    index: i + 1,
                    total: m.fields.len(),
                    step_text: self.words.text(
                        "step",
                        &[
                            ("index", &(i + 1).to_string()),
                            ("total", &m.fields.len().to_string()),
                        ],
                    ),
                    field: FieldView {
                        name: def.name.clone(),
                        kind: def.kind.as_wire(),
                        label: def.label.clone(),
                        hint: def.hint.clone(),
                        prefix: def.prefix.clone(),
                        // A secret is never put back into a view the host keeps.
                        value: if def.kind.is_secret() {
                            String::new()
                        } else {
                            self.values.get(i).cloned().unwrap_or_default()
                        },
                        error: self.problem.clone(),
                    },
                    remember: if def.kind == FieldKind::Phone {
                        self.remember_view()
                    } else {
                        None
                    },
                    next_label: self.words.text("next", &[]),
                    back_label: self.words.text("back", &[]),
                    cancel_label: self.words.text("cancel", &[]),
                }))
            }
            (At::Review, Some(m)) => {
                let mut lines = vec![ReviewLine {
                    label: self.words.text("review.amount", &[]),
                    value: self.amount_text.clone(),
                }];
                if let Some(merchant) = &self.merchant {
                    lines.push(ReviewLine {
                        label: self.words.text("review.to", &[]),
                        value: merchant.clone(),
                    });
                }
                lines.push(ReviewLine {
                    label: self.words.text("review.method", &[]),
                    value: m.view.label.clone(),
                });
                if let Ok(values) = self.canonical(now) {
                    for (def, value) in m.fields.iter().zip(values) {
                        if !value.is_empty() {
                            lines.push(ReviewLine {
                                label: def.label.clone(),
                                value: fields::mask(def.kind, &value),
                            });
                        }
                    }
                }
                View::Review(Box::new(ReviewPage {
                    chrome,
                    method: m.view.clone(),
                    review_title: self.words.text("review.title", &[]),
                    lines,
                    remember: self.remember_view(),
                    problem: self.problem.clone(),
                    pay_label: self.pay_label.clone(),
                    back_label: self.words.text("back", &[]),
                    cancel_label: self.words.text("cancel", &[]),
                }))
            }
            _ => View::ChooseMethod(Box::new(ChooseMethodPage {
                chrome,
                legend: self.legend.clone(),
                methods: self.methods.iter().map(|m| m.view.clone()).collect(),
                unsupported: self.unsupported.clone(),
                none_text: self.none_text.clone(),
                close_label: self.words.text("close", &[]),
            })),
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
            At::Field(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;
    use crate::model::Field;

    /// 2026-12-16.
    const NOW: i64 = 1_797_379_200;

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
        }
    }

    fn setup<'a>(rails: &'a [Rail], remembered: BTreeMap<String, String>) -> WizardSetup<'a> {
        WizardSetup {
            words: Words::new(Locale::parse(None), BTreeMap::new()),
            amount_text: "XAF 12,000".into(),
            merchant: Some("Acme".into()),
            chrome: Chrome {
                title: "Pay Acme".into(),
                amount_text: "XAF 12,000".into(),
                description: None,
                test_mode_text: None,
                support_text: None,
                accent: None,
                logo_base64: None,
            },
            memory: true,
            has_record: !remembered.is_empty(),
            remembered,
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
            Step::Quiet
        );
    }

    #[test]
    fn it_opens_on_the_choice_with_every_method_icon_and_kind() {
        let rails = two();
        let w = Wizard::new(setup(&rails, BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["kind"], "chooseMethod");
        assert_eq!(p["methods"][0]["code"], "mtn_momo");
        assert_eq!(p["methods"][0]["kind"], "mobile_money");
        assert_eq!(
            p["methods"][0]["iconUrl"],
            "https://api.example/icons/mtn_momo.png"
        );
        assert_eq!(p["methods"][1]["kind"], "card");
        assert_eq!(p["noneText"], serde_json::Value::Null);
    }

    #[test]
    fn a_single_method_skips_the_choice_and_back_then_leaves() {
        let rails = vec![rail("mtn_momo", vec![field("phone", "msisdn")])];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        assert_eq!(json(&w)["kind"], "field");
        assert!(w.at_first_page());
        assert_eq!(w.handle(Input::Back, NOW), Step::Leave);
    }

    #[test]
    fn a_method_with_no_fields_goes_straight_to_the_review() {
        let rails = vec![
            rail("free", vec![]),
            rail("mtn_momo", vec![field("phone", "m")]),
        ];
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "free".into(),
            },
            NOW,
        );
        assert_eq!(json(&w)["kind"], "review");
        assert_eq!(w.handle(Input::Back, NOW), Step::Show);
        assert_eq!(json(&w)["kind"], "chooseMethod");
    }

    #[test]
    fn choosing_a_method_opens_its_first_field_page_one_of_n() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "card".into(),
            },
            NOW,
        );
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert_eq!(
            (p["index"].as_u64(), p["total"].as_u64()),
            (Some(1), Some(3))
        );
        assert_eq!(p["field"]["kind"], "card_number");
        assert_eq!(p["stepText"], "Step 1 of 3");
        assert!(p["remember"].is_null(), "a card is never remembered");
    }

    #[test]
    fn an_unknown_method_is_ignored() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "nope".into(),
            },
            NOW,
        );
        assert_eq!(json(&w)["kind"], "chooseMethod");
    }

    #[test]
    fn next_validates_the_field_and_stays_with_an_error() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "mtn_momo".into(),
            },
            NOW,
        );
        set(&mut w, "12345");
        assert_eq!(w.handle(Input::Next, NOW), Step::Show);
        let p = json(&w);
        assert_eq!(p["kind"], "field");
        assert!(p["field"]["error"].as_str().unwrap().contains("Cameroon"));
        // Typing clears the error; a good number moves on.
        set(&mut w, "6 71 23 45 67");
        assert!(json(&w)["field"]["error"].is_null());
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["kind"], "review");
    }

    #[test]
    fn an_empty_required_field_says_it_is_required() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "mtn_momo".into(),
            },
            NOW,
        );
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["field"]["error"], "This field is required.");
    }

    #[test]
    fn a_card_walks_three_pages_then_reviews_with_a_masked_number() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "card".into(),
            },
            NOW,
        );
        set(&mut w, "4242 4242 4242 4242");
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["field"]["kind"], "expiry");
        set(&mut w, "11/26");
        w.handle(Input::Next, NOW);
        assert_eq!(
            json(&w)["field"]["kind"],
            "expiry",
            "a past month is refused"
        );
        set(&mut w, "08/29");
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["field"]["kind"], "cvc");
        set(&mut w, "123");
        w.handle(Input::Next, NOW);
        let p = json(&w);
        assert_eq!(p["kind"], "review");
        let text = p.to_string();
        assert!(text.contains("•••• 4242"));
        assert!(!text.contains("4242 4242"), "{text}");
        assert_eq!(p["payLabel"], "Pay XAF 12,000");
        match w.handle(Input::Pay, NOW) {
            Step::Pay(pay) => {
                assert_eq!(pay.rail, "card");
                assert_eq!(
                    pay.fields,
                    vec![
                        ("number".to_owned(), "4242424242424242".to_owned()),
                        ("expiry".to_owned(), "08/29".to_owned()),
                        ("cvc".to_owned(), "123".to_owned())
                    ]
                );
                assert_eq!(pay.phone, None);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn going_back_to_a_card_detail_clears_it_so_it_is_typed_again() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "card".into(),
            },
            NOW,
        );
        set(&mut w, "4242424242424242");
        w.handle(Input::Next, NOW);
        w.handle(Input::Back, NOW);
        // Empty again, so Next refuses instead of passing a number nobody sees.
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["field"]["error"], "This field is required.");
    }

    #[test]
    fn a_secret_is_not_put_back_into_a_view() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "card".into(),
            },
            NOW,
        );
        set(&mut w, "4242 4242 4242 4242");
        w.handle(Input::Next, NOW);
        w.handle(Input::Back, NOW);
        assert_eq!(json(&w)["field"]["value"], "");
    }

    #[test]
    fn back_walks_the_pages_in_reverse_and_leaves_from_the_choice() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "card".into(),
            },
            NOW,
        );
        set(&mut w, "4242424242424242");
        w.handle(Input::Next, NOW);
        set(&mut w, "08/29");
        w.handle(Input::Next, NOW);
        set(&mut w, "123");
        w.handle(Input::Next, NOW);
        assert_eq!(json(&w)["kind"], "review");
        for expect in ["cvc", "expiry", "card_number"] {
            assert_eq!(w.handle(Input::Back, NOW), Step::Show);
            assert_eq!(json(&w)["field"]["kind"], expect);
        }
        assert_eq!(w.handle(Input::Back, NOW), Step::Show);
        assert_eq!(json(&w)["kind"], "chooseMethod");
        assert_eq!(w.handle(Input::Back, NOW), Step::Leave);
    }

    #[test]
    fn cancel_and_close_leave_from_every_page() {
        let rails = two();
        for tap in [Input::Cancel, Input::Close] {
            let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
            assert_eq!(w.handle(tap.clone(), NOW), Step::Leave);
            w.handle(
                Input::SelectMethod {
                    code: "mtn_momo".into(),
                },
                NOW,
            );
            assert_eq!(w.handle(tap.clone(), NOW), Step::Leave);
            set(&mut w, "671234567");
            w.handle(Input::Next, NOW);
            assert_eq!(w.handle(tap, NOW), Step::Leave);
        }
    }

    #[test]
    fn pay_only_works_on_the_review_page() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        assert_eq!(w.handle(Input::Pay, NOW), Step::Show);
        w.handle(
            Input::SelectMethod {
                code: "mtn_momo".into(),
            },
            NOW,
        );
        set(&mut w, "671234567");
        assert_eq!(w.handle(Input::Pay, NOW), Step::Show);
        assert_eq!(json(&w)["kind"], "field");
        w.handle(Input::Next, NOW);
        let Step::Pay(pay) = w.handle(Input::Pay, NOW) else {
            panic!("pay");
        };
        assert_eq!(
            pay.fields,
            vec![("msisdn".to_owned(), "237671234567".to_owned())]
        );
        assert_eq!(pay.phone.as_deref(), Some("237671234567"));
        assert!(!pay.remember);
    }

    #[test]
    fn the_review_masks_the_phone_and_a_confirm_problem_shows_there() {
        let rails = two();
        let mut w = Wizard::new(setup(&rails, BTreeMap::new()));
        w.handle(
            Input::SelectMethod {
                code: "mtn_momo".into(),
            },
            NOW,
        );
        set(&mut w, "671234567");
        w.handle(Input::Next, NOW);
        w.fail_on_review("vpay could not be reached.".into());
        let p = json(&w);
        assert_eq!(p["problem"], "vpay could not be reached.");
        let text = p.to_string();
        assert!(
            text.contains("+237 6 71 •• •• 67") && !text.contains("671234567"),
            "{text}"
        );
    }

    #[test]
    fn a_remembered_number_prefills_its_rail_and_the_box_starts_ticked() {
        let rails = two();
        let mut mem = BTreeMap::new();
        mem.insert("mtn_momo".to_owned(), "237671234567".to_owned());
        let mut w = Wizard::new(setup(&rails, mem));
        w.handle(
            Input::SelectMethod {
                code: "mtn_momo".into(),
            },
            NOW,
        );
        let p = json(&w);
        assert_eq!(p["field"]["value"], "+237 6 71 23 45 67");
        assert_eq!(p["remember"]["checked"], true);
        w.handle(Input::SetRemember { remember: false }, NOW);
        w.handle(Input::Next, NOW);
        let Step::Pay(pay) = w.handle(Input::Pay, NOW) else {
            panic!("pay");
        };
        assert!(!pay.remember);
    }

    #[test]
    fn without_page_memory_there_is_no_box() {
        let rails = two();
        let mut s = setup(&rails, BTreeMap::new());
        s.memory = false;
        let mut w = Wizard::new(s);
        w.handle(
            Input::SelectMethod {
                code: "mtn_momo".into(),
            },
            NOW,
        );
        assert!(json(&w)["remember"].is_null());
        w.handle(Input::SetRemember { remember: true }, NOW);
        set(&mut w, "671234567");
        w.handle(Input::Next, NOW);
        let Step::Pay(pay) = w.handle(Input::Pay, NOW) else {
            panic!("pay");
        };
        assert!(!pay.remember);
    }

    #[test]
    fn no_method_this_sheet_can_take_says_so() {
        let w = Wizard::new(setup(&[], BTreeMap::new()));
        let p = json(&w);
        assert_eq!(p["kind"], "chooseMethod");
        assert!(
            p["noneText"]
                .as_str()
                .unwrap()
                .contains("no payment method")
        );
    }

    #[test]
    fn what_the_payer_typed_never_reaches_a_debug_print() {
        let printed = format!(
            "{:?} {:?}",
            Input::SetField {
                value: "4242424242424242".into()
            },
            Payment {
                rail: "card".into(),
                fields: vec![("number".into(), "4242424242424242".into())],
                phone: None,
                remember: false
            }
        );
        assert!(!printed.contains("4242"), "{printed}");
    }
}
