# Secrets: the chart creates none

Four Secrets must exist in the release namespace before install.

- `database.existingSecret` / `.existingSecretKey` (`vpay-database` / `url`): one key holding a full `postgres://` URL. Wrong: both Deployments fail to start.
- `signingKey.existingSecret` / `.key` (`vpay-oauth-signing-key` / `oauth-signing-key.pem`): a PEM RSA private key (PKCS#8 or PKCS#1). Wrong: the server exits 78.
- `envelopeKeys.existingSecret` / `.current` / `.next` (`vpay-envelope-keys` / `envelope-current.seed` / `envelope-next.seed`): two different 32-byte Ed25519 seeds as unpadded base64url. Wrong: the server exits 78.
- `rails.existingSecret` (`vpay-rails`): one key per `${VAR}` in the deployed image's `config/application.yml`; read it at every upgrade. Wrong: exit 78 on **both** Deployments.

The rail Secret is projected with `envFrom.secretRef`, so `kubectl describe pod` shows names, never values.

See also [the signing key and its rotation](signing-key.md). Back to the [chart](../README.md).
