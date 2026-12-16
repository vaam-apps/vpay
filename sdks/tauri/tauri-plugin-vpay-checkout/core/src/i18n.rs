//! Every word the sheet shows is resolved here, in Rust, so Kotlin and Swift
//! draw strings they were handed and never own a wording. The table is the
//! Flutter sheet's (`lib/src/sheet/i18n.dart`) restricted to what a native
//! push-only sheet shows. A host app can override any key per call.

use std::collections::BTreeMap;

const EN: &[(&str, &str)] = &[
    ("next", "Next"),
    ("back", "Back"),
    ("cancel", "Cancel"),
    ("step", "Step {index} of {total}"),
    ("rail.card", "Card"),
    ("choose.title", "How do you want to pay?"),
    ("field.text.label", "Details"),
    ("field.required", "This field is required."),
    ("field.email.label", "Email address"),
    ("field.email.hint", "name@example.com"),
    ("email.invalid", "Enter a valid email address."),
    ("field.card_number.label", "Card number"),
    ("field.card_number.hint", "1234 5678 9012 3456"),
    ("card_number.invalid", "Enter a valid card number."),
    ("field.expiry.label", "Expiry date"),
    ("field.expiry.hint", "MM/YY"),
    ("expiry.invalid", "Enter a valid expiry date, like 08/29."),
    ("field.cvc.label", "Security code"),
    ("field.cvc.hint", "123"),
    ("cvc.invalid", "Enter the 3 or 4 digit security code."),
    ("review.title", "Check and pay"),
    ("review.amount", "Amount"),
    ("review.method", "Pay with"),
    ("review.to", "To"),
    ("title.pay_to", "Pay {merchant}"),
    ("title.pay_to_unnamed", "Payment"),
    ("testmode", "Test mode: no money moves on this deployment."),
    ("support", "Support: {contact}"),
    ("rail.legend", "Choose how you want to pay"),
    ("rail.mtn_momo", "MTN Mobile Money"),
    ("rail.orange_money", "Orange Money"),
    ("rail.unsupported", "{rail} cannot be paid in this sheet."),
    (
        "rail.none",
        "This payment offers no payment method this sheet can take.",
    ),
    ("msisdn.label", "Mobile money number"),
    ("msisdn.prefix", "+237"),
    ("msisdn.hint", "6 71 23 45 67"),
    (
        "msisdn.invalid",
        "Enter a Cameroon mobile number: 6 followed by 8 digits, with or without +237.",
    ),
    ("pay", "Pay {amount}"),
    ("close", "Close"),
    ("done", "Done"),
    ("memory.remember", "Remember this number on this device"),
    (
        "memory.warning",
        "Anyone else who uses this device will see it. Do not tick this on a shared or borrowed phone.",
    ),
    ("state.loading", "Loading this payment..."),
    ("state.confirming", "Sending your payment request..."),
    ("state.waiting_title", "Check your phone"),
    (
        "state.waiting_body",
        "Approve {amount} on your phone. This updates on its own.",
    ),
    (
        "state.waiting_closing",
        "Your request is already sent. If you approve it, the payment still goes through.",
    ),
    ("outcome.succeeded_title", "Payment received"),
    (
        "outcome.succeeded_body",
        "{merchant} has been told you paid {amount}.",
    ),
    (
        "outcome.succeeded_body_unnamed",
        "Your payment of {amount} went through.",
    ),
    ("outcome.failed_title", "Payment not completed"),
    ("outcome.canceled_title", "Payment canceled"),
    (
        "outcome.canceled_body",
        "This payment was canceled. Nothing was taken.",
    ),
    ("outcome.timed_out_title", "Still waiting"),
    (
        "outcome.timed_out_body",
        "We did not hear back in time. If you approved the payment, it may still arrive.",
    ),
    ("outcome.provider_said", "What the payment provider said"),
    (
        "failure.insufficient_funds",
        "There was not enough money in the account.",
    ),
    (
        "failure.payer_timeout",
        "You did not approve the payment in time.",
    ),
    ("failure.payer_declined", "You declined the payment."),
    ("failure.invalid_payer", "That account cannot be charged."),
    (
        "failure.payer_limit_reached",
        "The account has reached its transaction limit.",
    ),
    ("failure.payer_account_blocked", "The account is blocked."),
    (
        "failure.invalid_payee",
        "The merchant account cannot receive this payment.",
    ),
    (
        "failure.payee_account_blocked",
        "The merchant account is blocked.",
    ),
    (
        "failure.provider_account_blocked",
        "The payment provider refused this merchant.",
    ),
    (
        "failure.provider_unavailable",
        "The payment provider could not be reached.",
    ),
    (
        "failure.provider_error",
        "The payment provider refused the payment and gave no reason.",
    ),
    ("failure.unknown", "The payment did not go through."),
    ("error.title", "This payment cannot continue"),
    (
        "error.session_not_found",
        "This payment link is not valid, or it has already been used.",
    ),
    (
        "error.expired",
        "This payment has expired. Go back and start again.",
    ),
    (
        "error.network",
        "vpay could not be reached. Check your connection and try again.",
    ),
    ("error.unexpected", "Something went wrong on our side."),
    (
        "error.rejected",
        "The payment was refused. Check the details and try again.",
    ),
    (
        "error.already_started",
        "This payment was already started or completed. Check your messages before trying again.",
    ),
    (
        "error.rate_limited",
        "Too many attempts. Wait a moment and try again.",
    ),
    (
        "error.provider_unavailable",
        "The payment provider is unavailable right now. Try again in a moment.",
    ),
    (
        "error.service_unavailable",
        "vpay is temporarily unavailable. Try again in a moment.",
    ),
    (
        "error.insecure",
        "This deployment is not served over https.",
    ),
    (
        "error.missing_secret",
        "This link is missing the credential that unlocks the payment.",
    ),
    (
        "error.redirect_unsupported",
        "This payment method needs a web page, which this sheet never opens.",
    ),
];

const FR: &[(&str, &str)] = &[
    ("next", "Suivant"),
    ("back", "Retour"),
    ("cancel", "Annuler"),
    ("step", "Étape {index} sur {total}"),
    ("rail.card", "Carte"),
    ("choose.title", "Comment voulez-vous payer ?"),
    ("field.text.label", "Détails"),
    ("field.required", "Ce champ est obligatoire."),
    ("field.email.label", "Adresse e-mail"),
    ("field.email.hint", "nom@exemple.com"),
    ("email.invalid", "Saisissez une adresse e-mail valide."),
    ("field.card_number.label", "Numéro de carte"),
    ("field.card_number.hint", "1234 5678 9012 3456"),
    (
        "card_number.invalid",
        "Saisissez un numéro de carte valide.",
    ),
    ("field.expiry.label", "Date d’expiration"),
    ("field.expiry.hint", "MM/AA"),
    (
        "expiry.invalid",
        "Saisissez une date d’expiration valide, comme 08/29.",
    ),
    ("field.cvc.label", "Code de sécurité"),
    ("field.cvc.hint", "123"),
    (
        "cvc.invalid",
        "Saisissez le code de sécurité à 3 ou 4 chiffres.",
    ),
    ("review.title", "Vérifiez et payez"),
    ("review.amount", "Montant"),
    ("review.method", "Payer avec"),
    ("review.to", "À"),
    ("title.pay_to", "Payer {merchant}"),
    ("title.pay_to_unnamed", "Paiement"),
    (
        "testmode",
        "Mode test : aucun argent ne circule sur ce déploiement.",
    ),
    ("support", "Assistance : {contact}"),
    ("rail.legend", "Choisissez comment payer"),
    (
        "rail.unsupported",
        "{rail} ne peut pas être réglé dans cette fenêtre.",
    ),
    (
        "rail.none",
        "Ce paiement n’offre aucun moyen que cette fenêtre sache traiter.",
    ),
    ("msisdn.label", "Numéro mobile money"),
    (
        "msisdn.invalid",
        "Saisissez un numéro mobile camerounais : 6 suivi de 8 chiffres, avec ou sans +237.",
    ),
    ("pay", "Payer {amount}"),
    ("close", "Fermer"),
    ("done", "Terminé"),
    ("memory.remember", "Mémoriser ce numéro sur cet appareil"),
    (
        "memory.warning",
        "Toute autre personne qui utilise cet appareil le verra. Ne cochez pas sur un téléphone partagé ou emprunté.",
    ),
    ("state.loading", "Chargement du paiement..."),
    ("state.confirming", "Envoi de votre demande de paiement..."),
    ("state.waiting_title", "Regardez votre téléphone"),
    (
        "state.waiting_body",
        "Validez {amount} sur votre téléphone. Cet écran se met à jour tout seul.",
    ),
    (
        "state.waiting_closing",
        "Votre demande est déjà envoyée. Si vous la validez, le paiement aboutit quand même.",
    ),
    ("outcome.succeeded_title", "Paiement reçu"),
    (
        "outcome.succeeded_body",
        "{merchant} a été informé que vous avez payé {amount}.",
    ),
    (
        "outcome.succeeded_body_unnamed",
        "Votre paiement de {amount} a abouti.",
    ),
    ("outcome.failed_title", "Paiement non abouti"),
    ("outcome.canceled_title", "Paiement annulé"),
    (
        "outcome.canceled_body",
        "Ce paiement a été annulé. Rien n’a été prélevé.",
    ),
    ("outcome.timed_out_title", "Toujours en attente"),
    (
        "outcome.timed_out_body",
        "Nous n’avons pas eu de réponse à temps. Si vous avez validé, le paiement peut encore arriver.",
    ),
    ("outcome.provider_said", "Ce qu’a répondu l’opérateur"),
    (
        "failure.insufficient_funds",
        "Le solde du compte est insuffisant.",
    ),
    (
        "failure.payer_timeout",
        "Vous n’avez pas validé le paiement à temps.",
    ),
    ("failure.payer_declined", "Vous avez refusé le paiement."),
    (
        "failure.invalid_payer",
        "Ce compte ne peut pas être débité.",
    ),
    (
        "failure.payer_limit_reached",
        "Le compte a atteint sa limite de transactions.",
    ),
    ("failure.payer_account_blocked", "Le compte est bloqué."),
    (
        "failure.invalid_payee",
        "Le compte du marchand ne peut pas recevoir ce paiement.",
    ),
    (
        "failure.payee_account_blocked",
        "Le compte du marchand est bloqué.",
    ),
    (
        "failure.provider_account_blocked",
        "L’opérateur a refusé ce marchand.",
    ),
    (
        "failure.provider_unavailable",
        "L’opérateur est injoignable.",
    ),
    (
        "failure.provider_error",
        "L’opérateur a refusé le paiement sans en donner la raison.",
    ),
    ("failure.unknown", "Le paiement n’a pas abouti."),
    ("error.title", "Ce paiement ne peut pas continuer"),
    (
        "error.session_not_found",
        "Ce lien de paiement n’est pas valide, ou il a déjà servi.",
    ),
    (
        "error.expired",
        "Ce paiement a expiré. Revenez en arrière et recommencez.",
    ),
    (
        "error.network",
        "vpay est injoignable. Vérifiez votre connexion et réessayez.",
    ),
    ("error.unexpected", "Un problème est survenu de notre côté."),
    (
        "error.rejected",
        "Le paiement a été refusé. Vérifiez les informations et réessayez.",
    ),
    (
        "error.already_started",
        "Ce paiement a déjà été lancé ou effectué. Vérifiez vos messages avant de réessayer.",
    ),
    (
        "error.rate_limited",
        "Trop de tentatives. Patientez un instant et réessayez.",
    ),
    (
        "error.provider_unavailable",
        "L’opérateur de paiement est indisponible pour le moment. Réessayez dans un instant.",
    ),
    (
        "error.service_unavailable",
        "vpay est momentanément indisponible. Réessayez dans un instant.",
    ),
    ("error.insecure", "Ce déploiement n’est pas servi en https."),
    (
        "error.missing_secret",
        "Ce lien n’a pas l’identifiant qui déverrouille le paiement.",
    ),
    (
        "error.redirect_unsupported",
        "Ce moyen de paiement demande une page web, que cette fenêtre n’ouvre jamais.",
    ),
];

/// A locale, from a BCP-47 tag: French for `fr*`, English otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locale {
    pub french: bool,
}

impl Locale {
    pub fn parse(tag: Option<&str>) -> Self {
        Self {
            french: tag.is_some_and(|t| t.trim().to_ascii_lowercase().starts_with("fr")),
        }
    }
}

/// The wording table for one call.
#[derive(Debug, Clone)]
pub struct Words {
    locale: Locale,
    overrides: BTreeMap<String, String>,
}

impl Words {
    pub fn new(locale: Locale, overrides: BTreeMap<String, String>) -> Self {
        Self { locale, overrides }
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    /// The text for `key` with `{name}` placeholders filled. An unknown key
    /// answers the key itself, so a missing string is visible and never blank.
    pub fn text(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let raw = self
            .overrides
            .get(key)
            .map(String::as_str)
            .or_else(|| self.locale.french.then(|| lookup(FR, key)).flatten())
            .or_else(|| lookup(EN, key))
            .unwrap_or(key);
        let mut out = raw.to_owned();
        for (name, value) in vars {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    /// A rail's label: the deployment's own `display_name` for the locale, else
    /// the translated `rail.{code}`, else the code.
    pub fn rail_label(
        &self,
        code: &str,
        configured: Option<(&Option<String>, &Option<String>)>,
    ) -> String {
        if let Some((en, fr)) = configured {
            let pick = if self.locale.french {
                fr.as_ref().or(en.as_ref())
            } else {
                en.as_ref().or(fr.as_ref())
            };
            if let Some(name) = pick.filter(|n| !n.is_empty()) {
                return name.clone();
            }
        }
        let key = format!("rail.{code}");
        let text = self.text(&key, &[]);
        if text == key { code.to_owned() } else { text }
    }
}

fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_falls_back_to_english_for_a_key_it_lacks() {
        let w = Words::new(Locale::parse(Some("fr-CM")), BTreeMap::new());
        assert_eq!(w.text("close", &[]), "Fermer");
        assert_eq!(w.text("rail.mtn_momo", &[]), "MTN Mobile Money");
    }

    #[test]
    fn an_override_wins_and_placeholders_fill() {
        let mut o = BTreeMap::new();
        o.insert("pay".to_owned(), "Send {amount}".to_owned());
        let w = Words::new(Locale::parse(None), o);
        assert_eq!(w.text("pay", &[("amount", "XAF 500")]), "Send XAF 500");
        assert_eq!(w.text("nope", &[]), "nope");
    }

    #[test]
    fn a_rail_label_prefers_the_deployments_own_name() {
        let w = Words::new(Locale::parse(Some("fr")), BTreeMap::new());
        assert_eq!(
            w.rail_label(
                "mtn_momo",
                Some((&Some("MoMo".into()), &Some("MoMo FR".into())))
            ),
            "MoMo FR"
        );
        assert_eq!(w.rail_label("notchpay", None), "notchpay");
    }
}
