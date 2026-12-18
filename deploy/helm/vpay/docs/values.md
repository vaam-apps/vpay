# A minimal `my-values.yaml`

```yaml
images:
  # One image for both backend workloads. Pin it by digest.
  server: { digest: "sha256:<64 hex>" }

config:
  profile: production
  createOverlayConfigMap: true
  overlay: |
    deployment:
      name: vpay
      livemode: true
      public_base_url: https://api.vpay.example
    providers:
      - code: mtn_momo
        host: { url: https://proxy.momoapi.mtn.com, label: mtn-production }
        currency: XAF
        settings:
          subscription_key_header: Ocp-Apim-Subscription-Key
          target_environment: mtncameroon
          api_user: ${MTN_API_USER}
        credentials:
          subscription_key: ${MTN_SUBSCRIPTION_KEY}
          api_key: ${MTN_API_KEY}
    # ... and the rest of the deployment's configuration

ingress:
  enabled: true
  host: api.vpay.example

networkPolicy:
  enabled: true
  database:
    cidrs: ["10.0.4.7/32"]
```

See also [using the chart as a dependency](dependency.md). Back to the [chart](../README.md).
