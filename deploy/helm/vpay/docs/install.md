# Install from a checkout

```bash
# 1. The four Secrets this chart references but does not create.
kubectl create secret generic vpay-database \
  --from-literal=url='postgres://vpay:...@db.example:5432/vpay?sslmode=require'

kubectl create secret generic vpay-oauth-signing-key \
  --from-file=oauth-signing-key.pem=./oauth-signing-key.pem

# The signed /v1 transport's two Ed25519 response seeds. Generate them
# off-cluster, keep the .pub halves (merchants pin those), and NEVER reuse
# a throwaway key from `.e2e/`:
#   cargo xtask gen-envelope-key --out ./envelope --name current
#   cargo xtask gen-envelope-key --out ./envelope --name next
kubectl create secret generic vpay-envelope-keys \
  --from-file=envelope-current.seed=./envelope/current.seed \
  --from-file=envelope-next.seed=./envelope/next.seed

# One key per ${VAR} in the baked config of the image you deploy:
#   grep -o '${[A-Z_]*}' config/application.yml | sort -u
# Use --from-env-file, not --from-literal: a credential on a command line
# lands in shell history and `ps`. See rotate-rail-credentials.md, section 2.
umask 077 && : > rails.env && chmod 600 rails.env && "${EDITOR:-vi}" rails.env
kubectl create secret generic vpay-rails --from-env-file=rails.env
shred -u rails.env 2>/dev/null || rm -f rails.env

# 2. Render it and read it.
helm template vpay deploy/helm/vpay -f my-values.yaml | less

# 3. Install.
helm upgrade --install vpay deploy/helm/vpay -f my-values.yaml
```

What goes in `vpay-rails`: [the rails Secret](rails-secret.md). Back to the [chart](../README.md).
