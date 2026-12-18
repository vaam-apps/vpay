<!-- markdownlint-disable MD033 -->

# Rails compared

Rails differ in how the payer acts. They agree on the rules.

<p>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)"
          srcset="brand/matrix-narrow-dark.svg">
  <source media="(max-width: 600px) and (prefers-color-scheme: light)"
          srcset="brand/matrix-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)"
          srcset="brand/matrix-dark.svg">
  <img alt="Table 1. MTN MoMo and Notch Pay are push rails: status processing
       after confirm, and the payer can act before vpay writes. Orange Money
       is a redirect rail: status requires_action, and the payer cannot. For
       all three, a callback moves no money, the status read is the truth,
       one conformance suite applies and webhooks use the Stripe scheme.
       Refunds are built for MTN MoMo only."
       src="brand/matrix-light.svg" width="100%">
</picture>
</p>
How each rail plugs in: [rails.md](rails.md).
