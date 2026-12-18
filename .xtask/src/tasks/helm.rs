//! The chart's offline checks and the release dry run: `helm-check`, `test-alert-rules` and
//! `release-dry-run`. None of them needs a cluster or a registry (kubeconform downloads schemas).

use std::path::Path;

use super::sh::{Cmd, R, TempDir, need, read, rm_rf, run_self, say, write};

const CHART: &str = "deploy/helm/vpay";
const WRAPPER: &str = "deploy/helm/fixtures/wrapper";
const GATEWAY_API: &str = "gateway.networking.k8s.io/v1";
const IMAGE_NAMESPACE: &str = "vaam-apps";

/// The guards `ci/guards/` must hold, one fixture set each, sorted.
const EXPECTED_GUARDS: &[&str] = &[
    "checkout-not-templated-by-default",
    "checkout-templated-when-enabled",
    "connection-budget",
    "dashboard-public-origin",
    "database-secret",
    "envelope-keys-secret",
    "extra-env-collision",
    "grace-period",
    "image-digest-format",
    "ingress-host",
    "networkpolicy-database",
    "networkpolicy-management-ingress",
    "networkpolicy-management-route",
    "networkpolicy-service-ingress",
    "observability-port",
    "overlay-empty",
    "pdb-minavailable",
    "provider-callback-routable",
    "rails-egress-except",
    "rails-secret",
    "rate-limit-ordering",
    "route-attachment",
    "route-rate-limit",
    "signing-key-secret",
    "worker-concurrency-pool",
    "worker-replicas",
];

fn fail<T>(msg: &str) -> R<T> {
    Err(format!("helm-check: FAIL — {msg}"))
}

/// `helm template vpay <path> <extra...>`, stdout on success; the combined output on failure.
fn template(path: &str, extra: &[&str]) -> Result<String, String> {
    let out = Cmd::new("helm")
        .args(["template", "vpay", path])
        .args(extra)
        .capture()?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stderr),
            stdout
        ))
    }
}

fn template_ok(path: &str, extra: &[&str]) -> R<String> {
    template(path, extra).map_err(|e| format!("helm template failed: {e}"))
}

/// The guard name of a fixture file name: the file name without `.yaml` and without a trailing
/// `.<digits>` variant suffix.
pub fn guard_name(file: &str) -> String {
    let base = file.strip_suffix(".yaml").unwrap_or(file);
    match base.rsplit_once('.') {
        Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) => {
            head.to_owned()
        }
        _ => base.to_owned(),
    }
}

/// `grep -B<n>`: every line equal to `exact`, with up to `n` lines before it.
pub fn window_before(text: &str, exact: &str, n: usize) -> String {
    let ls: Vec<&str> = text.lines().collect();
    let mut keep = vec![false; ls.len()];
    for (i, l) in ls.iter().enumerate() {
        if *l == exact {
            for k in keep.iter_mut().take(i + 1).skip(i.saturating_sub(n)) {
                *k = true;
            }
        }
    }
    ls.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(l, _)| format!("{l}\n"))
        .collect()
}

/// `sed -n '/^start$/,/^end$/p'`: each range from a line equal to `start` through the next line
/// equal to `end` (or the end of the text).
pub fn ranges(text: &str, start: &str, end: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for l in text.lines() {
        if !inside && l == start {
            inside = true;
            out.push_str(l);
            out.push('\n');
            continue;
        }
        if inside {
            out.push_str(l);
            out.push('\n');
            if l == end {
                inside = false;
            }
        }
    }
    out
}

/// The text from the first line ending in `suffix` to the end (`awk '/suffix$/,0'`).
pub fn from_line_ending(text: &str, suffix: &str) -> String {
    let mut out = String::new();
    let mut on = false;
    for l in text.lines() {
        if !on && l.ends_with(suffix) {
            on = true;
        }
        if on {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

/// Every `nginx.ingress.kubernetes.io/limit-rps: "<n>"` value in `text`, in order.
pub fn limit_rps(text: &str) -> Vec<u64> {
    let key = "nginx.ingress.kubernetes.io/limit-rps: \"";
    text.lines()
        .filter_map(|l| {
            let rest = &l[l.find(key)? + key.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect()
}

fn line_eq(text: &str, s: &str) -> bool {
    text.lines().any(|l| l == s)
}

/// An env entry `- name: VAR` followed by the line `value: "want"`.
fn env_has(text: &str, var: &str, want: &str) -> bool {
    let ls: Vec<&str> = text.lines().collect();
    ls.iter().enumerate().any(|(i, l)| {
        l.ends_with(&format!("- name: {var}"))
            && ls
                .get(i + 1)
                .is_some_and(|n| n.contains(&format!("value: \"{want}\"")))
    })
}

/// True when the lowercased message says an unknown key `bogus` was refused as an additional property.
pub fn refused_as_additional_property(message: &str) -> bool {
    let m = message.to_lowercase();
    ["additional property ", "additional properties "]
        .iter()
        .any(|p| {
            m.match_indices(p).any(|(i, _)| {
                let rest = &m[i + p.len()..];
                rest.starts_with("bogus") || rest.starts_with("'bogus")
            })
        })
}

fn sorted_dir_files(dir: &Path, ext: &str) -> R<Vec<String>> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(ext))
        .collect();
    v.sort();
    Ok(v)
}

fn guards(root: &Path, chart: &str) -> R<usize> {
    step("template guards (each fixture must FAIL, by its own guard's name)");
    let dir = root.join(chart).join("ci/guards");
    let files = sorted_dir_files(&dir, ".yaml")?;
    let mut found: Vec<String> = files.iter().map(|f| guard_name(f)).collect();
    found.sort();
    found.dedup();
    if found != EXPECTED_GUARDS {
        return Err(format!(
            "helm-check: FAIL — ci/guards/ holds a different set of guards than this job expects.\n  expected: {}\n  found:    {}",
            EXPECTED_GUARDS.join(" "),
            found.join(" ")
        ));
    }
    let mut fired = Vec::new();
    for f in &files {
        let base = f.trim_end_matches(".yaml");
        let name = guard_name(f);
        let path = format!("{chart}/ci/guards/{f}");
        match template(chart, &["-f", &path]) {
            Ok(_) => {
                return fail(&format!(
                    "fixture '{base}' did not fire; {path} rendered successfully"
                ));
            }
            Err(message) => {
                if !message.contains(&format!("guard \"{name}\"")) {
                    return Err(format!(
                        "helm-check: FAIL — {path} failed, but not with guard '{name}':\n{message}"
                    ));
                }
            }
        }
        if base == name {
            say(&format!("    guard \"{name}\" fired"));
        } else {
            say(&format!("    guard \"{name}\" fired (variant {base})"));
        }
        fired.push(name);
    }
    fired.sort();
    fired.dedup();
    if fired.len() != EXPECTED_GUARDS.len() {
        return fail(&format!(
            "{} fixtures fired only {} distinct guards, expected {}",
            files.len(),
            fired.len(),
            EXPECTED_GUARDS.len()
        ));
    }
    say(&format!(
        "    {} fixtures, {} guards, all fired by name ({} expected)",
        files.len(),
        fired.len(),
        EXPECTED_GUARDS.len()
    ));
    Ok(fired.len())
}

fn step(msg: &str) {
    println!("==> {msg}");
}

/// `cargo xtask helm-check`.
pub fn helm_check(root: &Path) -> R {
    need("helm-check", &["helm", "kubeconform"])?;
    let (chart, wrapper) = (CHART, WRAPPER);
    let full_values = format!("{chart}/ci/values-full.yaml");
    let route_values = format!("{chart}/ci/values-route.yaml");
    let route_np_values = format!("{chart}/ci/values-route-networkpolicy.yaml");
    let tmp = TempDir::new("helm-check")?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            rm_rf(&self.0.join("charts"));
            rm_rf(&self.0.join("Chart.lock"));
        }
    }
    let _cleanup = Cleanup(root.join(wrapper));
    std::env::set_current_dir(root).map_err(|e| e.to_string())?;

    step(
        "helm lint (defaults, ci/values-full.yaml, ci/values-route.yaml, ci/values-route-networkpolicy.yaml)",
    );
    Cmd::new("helm").args(["lint", chart]).run()?;
    for v in [&full_values, &route_values, &route_np_values] {
        Cmd::new("helm").args(["lint", chart, "-f", v]).run()?;
    }
    step("helm template");
    let default = template_ok(chart, &[])?;
    let full = template_ok(chart, &["-f", &full_values])?;
    let route = template_ok(chart, &["-f", &route_values, "--api-versions", GATEWAY_API])?;
    let route_np = template_ok(
        chart,
        &["-f", &route_np_values, "--api-versions", GATEWAY_API],
    )?;
    write(&tmp.path().join("default.yaml"), &default)?;

    let guard_count = guards(root, chart)?;

    step("checkout page: absent by default, present when enabled");
    if default.contains("-checkout") {
        let hits: Vec<&str> = default
            .lines()
            .filter(|l| l.contains("-checkout"))
            .collect();
        return Err(format!(
            "helm-check: FAIL — the default render names a checkout object, but checkout.enabled defaults to false:\n{}",
            hits.join("\n")
        ));
    }
    let checkout_window = window_before(&full, "  name: vpay-checkout", 20);
    for kind in ["Deployment", "Service", "Ingress"] {
        if !line_eq(&checkout_window, &format!("kind: {kind}")) {
            return fail(&format!(
                "ci/values-full.yaml enables the checkout page but rendered no {kind} for it"
            ));
        }
    }
    say("    default: no checkout object; ci/values-full.yaml: Deployment + Service + Ingress");
    step("checkout page: branding.yaml and config.yaml mounted when set");
    if !line_eq(&checkout_window, "kind: ConfigMap") {
        return fail(
            "ci/values-full.yaml sets checkout.branding but rendered no ConfigMap vpay-checkout",
        );
    }
    for needle in [
        "branding.yaml: |",
        "config.yaml: |",
        "checksum/checkout-files: ",
        "mountPath: /etc/vpay/checkout",
    ] {
        if !full.contains(needle) {
            return fail(&format!(
                "ci/values-full.yaml sets the checkout files but the render has no '{needle}'"
            ));
        }
    }
    say(
        "    ci/values-full.yaml: ConfigMap with both files, mounted at /etc/vpay/checkout, checksum annotation",
    );

    step("management tier and dashboard: absent by default, present when enabled");
    for name in ["-management", "-dashboard"] {
        if default.contains(name) {
            let hits: Vec<&str> = default.lines().filter(|l| l.contains(name)).collect();
            return Err(format!(
                "helm-check: FAIL — the default render names a {name} object, but management.enabled and dashboard.enabled both default to false:\n{}",
                hits.join("\n")
            ));
        }
    }
    for name in ["vpay-management", "vpay-dashboard"] {
        for kind in ["Deployment", "Service"] {
            let window = window_before(&full, &format!("  name: {name}"), 20);
            if !line_eq(&window, &format!("kind: {kind}")) {
                return fail(&format!(
                    "ci/values-full.yaml enables management and dashboard but rendered no {kind} for {name}"
                ));
            }
        }
    }
    if !line_eq(&full, "kind: HorizontalPodAutoscaler") {
        return fail(
            "ci/values-full.yaml enables server.autoscaling but rendered no HorizontalPodAutoscaler",
        );
    }
    let sm = template_ok(
        chart,
        &[
            "-f",
            &full_values,
            "--show-only",
            "templates/servicemonitor.yaml",
        ],
    )?;
    for component in ["server", "worker", "management"] {
        if !line_eq(&sm, &format!("  name: vpay-{component}")) {
            return fail(&format!(
                "ci/values-full.yaml rendered no ServiceMonitor for vpay-{component}; its /metrics port would be scraped by nothing"
            ));
        }
    }
    if sm.lines().any(|l| {
        let t = l.trim_start();
        l.starts_with(char::is_whitespace)
            && (t == "name: vpay-dashboard" || t == "app.kubernetes.io/component: dashboard")
    }) {
        return fail(
            "a ServiceMonitor names -dashboard, but that workload exports no Prometheus metrics and its Service carries no metrics port; the scrape would error rather than return nothing",
        );
    }
    say("    ServiceMonitors: server, worker, management (not dashboard — it exports no metrics)");
    say(
        "    default: no -management or -dashboard object, no HPA; ci/values-full.yaml: both Deployments + Services, HPA",
    );

    step("dashboard sign-in env: written when set, absent when not");
    let dash_env = template_ok(
        chart,
        &[
            "-f",
            &full_values,
            "--show-only",
            "templates/deployment-dashboard.yaml",
        ],
    )?;
    for (var, want) in [
        ("VPAY_DASHBOARD_CLIENT_ID", "vpay-dashboard"),
        (
            "VPAY_DASHBOARD_REDIRECT_URI",
            "https://dash.example/dash/v1/callback",
        ),
        ("VPAY_DASHBOARD_SCOPE", "dashboard:read"),
        (
            "VPAY_DASHBOARD_SSO_ISSUER",
            "https://idp.example/realms/vpay",
        ),
    ] {
        if !env_has(&dash_env, var, want) {
            return fail(&format!(
                "ci/values-full.yaml sets the value behind {var} but the dashboard Deployment does not carry {var}={want}"
            ));
        }
    }
    let dash_bare = template_ok(
        chart,
        &[
            "--set",
            "dashboard.enabled=true",
            "--set",
            "dashboard.publicOrigin=https://dash.example",
            "--show-only",
            "templates/deployment-dashboard.yaml",
        ],
    )?;
    if !dash_bare
        .lines()
        .any(|l| l.ends_with("- name: VPAY_DASHBOARD_PUBLIC_ORIGIN"))
    {
        return fail(
            "the bare dashboard render lost VPAY_DASHBOARD_PUBLIC_ORIGIN, the one variable it must always carry",
        );
    }
    for var in [
        "VPAY_DASHBOARD_CLIENT_ID",
        "VPAY_DASHBOARD_REDIRECT_URI",
        "VPAY_DASHBOARD_SCOPE",
        "VPAY_DASHBOARD_SSO_ISSUER",
    ] {
        if dash_bare.contains(var) {
            return fail(&format!(
                "the dashboard Deployment carries {var} although dashboard.clientId, redirectUri, scope and ssoIssuer are all unset; an absent variable is how the app learns no sign-in is configured"
            ));
        }
    }
    say(
        "    ci/values-full.yaml: client id, redirect URI, scope and SSO issuer written; enabled with none set: none rendered",
    );

    step("/svc/v1: reachable on -server, not on -management, published to nothing");
    let np = template_ok(
        chart,
        &[
            "-f",
            &full_values,
            "--show-only",
            "templates/networkpolicy.yaml",
        ],
    )?;
    let server_np = ranges(&np, "  name: vpay-server", "---");
    let management_np = ranges(&np, "  name: vpay-management", "---");
    if !server_np.contains("app.kubernetes.io/name: vaam-api") {
        return fail(
            "ci/values-full.yaml sets networkPolicy.serviceIngress.peers but the -server NetworkPolicy admits no such peer; the service that calls /svc/v1 would be dropped by the CNI",
        );
    }
    if management_np.contains("app.kubernetes.io/name: vaam-api") {
        return fail(
            "the -management NetworkPolicy admits the /svc/v1 caller; /svc/v1 is on -server, and the management tier admits the dashboard alone",
        );
    }
    for values in ["values-route.yaml", "values-route-networkpolicy.yaml"] {
        let published = template_ok(
            chart,
            &[
                "-f",
                &format!("{chart}/ci/{values}"),
                "--api-versions",
                GATEWAY_API,
                "--show-only",
                "templates/httproute.yaml",
            ],
        )?;
        if published.contains("/svc") {
            return fail(&format!(
                "ci/{values} publishes /svc/v1 at the Gateway; it is a service-to-service route and has no business on a public listener"
            ));
        }
    }
    let ingress_paths = template_ok(
        chart,
        &["-f", &full_values, "--show-only", "templates/ingress.yaml"],
    )?;
    if ingress_paths.contains("/svc") {
        return fail(
            "ci/values-full.yaml publishes /svc/v1 on the Ingress; it is a service-to-service route and has no business on a public listener",
        );
    }
    say(
        "    -server admits the /svc/v1 caller; -management does not; no HTTPRoute or Ingress carries /svc",
    );

    step("ingress rate limit");
    if !ingress_paths.contains("nginx.ingress.kubernetes.io/limit-rps") {
        return fail("no limit-rps annotation in the rendered Ingress");
    }
    let rps = limit_rps(&ingress_paths);
    let [v1_rps, token_rps] = rps.as_slice() else {
        return fail(&format!(
            "expected two Ingress objects each carrying limit-rps, found {}",
            rps.len()
        ));
    };
    if token_rps > v1_rps {
        return fail(&format!(
            "the token Ingress limit-rps ({token_rps}) is looser than /v1's ({v1_rps})"
        ));
    }
    say(&format!(
        "    /v1 limit-rps={v1_rps}, /v1/oauth/token limit-rps={token_rps} (tighter, as intended)"
    ));
    let provider = template_ok(
        chart,
        &[
            "-f",
            &full_values,
            "--show-only",
            "templates/ingress-provider.yaml",
        ],
    )?;
    if !provider.contains("path: /provider") {
        return fail("the rendered provider Ingress does not carry a /provider path");
    }
    let prps = limit_rps(&provider);
    let [provider_rps] = prps.as_slice() else {
        return fail(&format!(
            "expected exactly one provider Ingress carrying limit-rps, found {}",
            prps.len()
        ));
    };
    if provider_rps > v1_rps {
        return fail(&format!(
            "the provider Ingress limit-rps ({provider_rps}) is looser than /v1's ({v1_rps}), on the one UNAUTHENTICATED route"
        ));
    }
    say(&format!(
        "    /provider limit-rps={provider_rps} (no looser than /v1's, on the unauthenticated route)"
    ));

    step("httproute rate limit");
    let route_only = template_ok(
        chart,
        &[
            "-f",
            &route_values,
            "--api-versions",
            GATEWAY_API,
            "--show-only",
            "templates/httproute.yaml",
        ],
    )?;
    if route_only.contains("type: ExtensionRef") {
        say(
            "    /v1/oauth/token carries an ExtensionRef filter (the controller's own rate-limit object)",
        );
    } else if route_only.contains("vpay/rate-limited-by:") {
        say("    the route declares vpay/rate-limited-by (enforced outside the chart)");
    } else {
        return fail(
            "the rendered HTTPRoute neither carries an ExtensionRef filter on the token rule nor declares vpay/rate-limited-by; ADR-0009 assumes a rate limit that nothing here would apply",
        );
    }
    step("httproute renders nothing without the Gateway API CRDs");
    if template_ok(chart, &["-f", &route_values])?.contains("kind: HTTPRoute") {
        return fail(&format!(
            "an HTTPRoute rendered without --api-versions {GATEWAY_API}, so the .Capabilities guard is not doing its job"
        ));
    }
    say(&format!(
        "    no HTTPRoute without --api-versions {GATEWAY_API}"
    ));
    step("httproute routes the rail callback");
    if !route_only.contains("value: \"/provider\"") {
        return fail(
            "the rendered HTTPRoute carries no /provider rule; every MTN MoMo and Orange Money callback would be dropped at the Gateway",
        );
    }
    say("    /provider is a rule on the rendered HTTPRoute");

    step("management tier: the /dash/v1 route and its NetworkPolicy agree");
    if !route_np.contains("value: /dash/v1") {
        return fail(
            "ci/values-route-networkpolicy.yaml enables management and route but rendered no /dash/v1 HTTPRoute rule",
        );
    }
    if !line_eq(&route_np, "  name: vpay-management") {
        return fail("ci/values-route-networkpolicy.yaml rendered no -management object at all");
    }
    let np_all = template_ok(
        chart,
        &[
            "-f",
            &route_np_values,
            "--api-versions",
            GATEWAY_API,
            "--show-only",
            "templates/networkpolicy.yaml",
        ],
    )?;
    if !from_line_ending(&np_all, "name: vpay-management")
        .contains("kubernetes.io/metadata.name: traefik")
    {
        return fail(
            "the -management NetworkPolicy does not admit the Gateway's namespace, but the HTTPRoute publishes /dash/v1 at a Gateway in it. Every /dash/v1 request would be dropped by the CNI with every object reporting healthy.",
        );
    }
    say("    /dash/v1 is published AND the -management policy admits the Gateway's namespace");

    step("wrapper chart (vpay as a subchart of a parent that sets global)");
    let _ = Cmd::new("helm")
        .args(["dependency", "build", wrapper])
        .capture()?;
    Cmd::new("helm").args(["lint", wrapper]).run()?;
    let wrapped = template_ok(wrapper, &[])?;
    if !line_eq(&wrapped, "kind: Deployment") {
        return fail("the wrapper rendered no Deployment; the dependency contributed nothing");
    }
    let strip = |t: &str| {
        t.lines()
            .filter(|l| !l.starts_with("# Source:"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    if strip(&default) != strip(&wrapped) {
        return fail(
            "vpay rendered under a parent chart is not what it renders as the root; `global` changed something",
        );
    }
    match template(wrapper, &["--set", "vpay.bogus=1"]) {
        Ok(_) => {
            return fail("an unknown key under vpay: was accepted; the schema is no longer closed");
        }
        Err(closed) => {
            if !refused_as_additional_property(&closed) {
                return Err(format!(
                    "helm-check: FAIL — an unknown key under vpay: was refused, but not by the schema:\n{closed}"
                ));
            }
        }
    }
    say("    global accepted, same objects as the root render, unknown keys still refused");

    step("kubeconform (downloads schemas — needs network)");
    let files =
        ["default", "full", "route", "route-np"].map(|n| tmp.path().join(format!("{n}.yaml")));
    let [f_default, f_full, f_route, f_route_np] = &files;
    write(f_default, &default)?;
    write(f_full, &full)?;
    write(f_route, &route)?;
    write(f_route_np, &route_np)?;
    Cmd::new("kubeconform")
        .args(["-strict", "-summary", "-schema-location", "default", "-schema-location"])
        .arg("https://raw.githubusercontent.com/datreeio/CRDs-catalog/main/{{.Group}}/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json")
        .args(files.iter().map(|p| p.display().to_string()))
        .run()?;
    say(&format!(
        "helm-check: ok — lint, 4 renders, {guard_count} guards, dashboard sign-in env (both shapes), rate limit (both paths), rail callback (both paths), management route/policy coherence, wrapper chart (global), kubeconform. No cluster was involved."
    ));
    Ok(())
}

/// The names after `- alert:` lines, as `sed -n 's/^ *- alert: *//p'` prints them, sorted.
pub fn rendered_alerts(rules: &str) -> Vec<String> {
    let mut v: Vec<String> = rules
        .lines()
        .filter_map(|l| {
            l.trim_start_matches(' ')
                .strip_prefix("- alert:")
                .map(|r| r.trim_start_matches(' ').to_owned())
        })
        .collect();
    v.sort();
    v
}

/// The names after `alertname:` lines, sorted and unique.
pub fn tested_alerts(tests: &str) -> Vec<String> {
    let mut v: Vec<String> = tests
        .lines()
        .filter_map(|l| {
            l.trim_start_matches(' ')
                .strip_prefix("alertname:")
                .map(|r| r.trim_start_matches(' ').to_owned())
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Whether `alert` has a firing case (`exp_labels:`) and a silent case (`exp_alerts: []`) in the tests.
pub fn cases_of(tests: &str, alert: &str) -> (bool, bool) {
    let (mut fires, mut quiet) = (false, false);
    let mut current = "";
    for l in tests.lines() {
        if let Some(rest) = l.trim_start_matches(' ').strip_prefix("alertname: ") {
            current = rest.split_whitespace().next().unwrap_or("");
            continue;
        }
        if current == alert {
            if l.contains("exp_alerts: []") {
                quiet = true;
            }
            if l.contains("exp_labels:") {
                fires = true;
            }
        }
    }
    (fires, quiet)
}

/// `cargo xtask test-alert-rules`.
pub fn test_alert_rules(root: &Path) -> R {
    need("test-alert-rules", &["helm", "promtool"])?;
    let tests_path = root.join(CHART).join("ci/prometheusrule.test.yaml");
    let tests = read(&tests_path)?;
    let tmp = TempDir::new("alert-rules")?;
    let rendered = Cmd::new("helm")
        .args([
            "template",
            "vpay",
            CHART,
            "--set",
            "metrics.prometheusRule.enabled=true",
            "--show-only",
            "templates/prometheusrule.yaml",
        ])
        .dir(root)
        .output()?;
    let mut rules = String::new();
    let mut inside = false;
    let mut first = true;
    for l in rendered.lines() {
        if !inside && l == "spec:" {
            inside = true;
        }
        if inside {
            if first {
                first = false;
                continue;
            }
            rules.push_str(l.strip_prefix("  ").unwrap_or(l));
            rules.push('\n');
        }
    }
    if !line_eq(&rules, "groups:") {
        return Err(
            "test-alert-rules: FAIL — no spec.groups in the rendered PrometheusRule".into(),
        );
    }
    let rules_path = tmp.path().join("rules.yaml");
    write(&rules_path, &rules)?;
    Cmd::new("promtool")
        .args(["check", "rules"])
        .arg(rules_path.display().to_string())
        .run()?;
    let alerts = rendered_alerts(&rules);
    let tested = tested_alerts(&tests);
    if alerts != tested {
        return Err(format!(
            "test-alert-rules: FAIL — the chart renders different alerts than {} tests.\n  rendered: {}\n  tested:   {}",
            tests_path.display(),
            alerts.join(" "),
            tested.join(" ")
        ));
    }
    for alert in &alerts {
        let (fires, quiet) = cases_of(&tests, alert);
        if !(fires && quiet) {
            let has = format!(
                "{} {}",
                if fires { "fires" } else { "" },
                if quiet { "quiet" } else { "" }
            );
            return Err(format!(
                "test-alert-rules: FAIL — {alert} needs a firing case and a silent case in {} (has: {has})",
                tests_path.display()
            ));
        }
    }
    let copy = tmp.path().join(tests_path.file_name().unwrap_or_default());
    write(&copy, &tests)?;
    Cmd::new("promtool")
        .args(["test", "rules"])
        .arg(copy.display().to_string())
        .run()?;
    say(&format!(
        "test-alert-rules: ok — {} rules, each with a firing and a silent case, against synthetic series. No real Prometheus has ever scraped vpay.",
        alerts.len()
    ));
    Ok(())
}

/// The chart's `version:` from Chart.yaml.
pub fn chart_version(chart_yaml: &str) -> Option<String> {
    chart_yaml.lines().find_map(|l| {
        l.strip_prefix("version:").map(|r| {
            r.trim_start_matches(' ')
                .split([' ', '#'])
                .next()
                .unwrap_or("")
                .to_owned()
        })
    })
}

/// `cargo xtask release-dry-run`: build the three images for this host's platform, check and
/// package the chart. Everything but the registry steps.
pub fn release_dry_run(root: &Path) -> R {
    need("release-dry-run", &["docker", "helm", "kubeconform"])?;
    if !Cmd::new("docker")
        .args(["buildx", "version"])
        .capture()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Err(
            "release-dry-run: needs 'docker buildx' (the workflow uses it for every build)".into(),
        );
    }
    let platform = match std::env::consts::ARCH {
        "x86_64" => "linux/amd64",
        "aarch64" => "linux/arm64",
        other => {
            return Err(format!(
                "release-dry-run: unknown host arch '{other}'; the release images are amd64 and arm64 only"
            ));
        }
    };
    say(&format!(
        "==> building for {platform} only (the other architecture needs the registry's multi-platform builder)"
    ));
    for (name, file, target) in [
        ("vpay-server", "backends/Dockerfile", "server"),
        ("vpay-dashboard", "frontends/Dockerfile", "runner"),
        ("vpay-checkout", "frontends/Dockerfile", "checkout"),
    ] {
        say(&format!("==> {name} ({file}, target {target})"));
        Cmd::new("docker")
            .args([
                "buildx",
                "build",
                "--platform",
                platform,
                "--file",
                file,
                "--target",
                target,
            ])
            .arg("--tag")
            .arg(format!("ghcr.io/{IMAGE_NAMESPACE}/{name}:dry-run"))
            .args(["--provenance=false", "--sbom=false", "--push=false", "."])
            .dir(root)
            .run()?;
    }
    say("==> helm-check");
    run_self(&["helm-check"])?;
    say("==> helm package (the one step of publish-chart that needs no registry)");
    let out = TempDir::new("chart-out")?;
    Cmd::new("helm")
        .args(["package", CHART, "--destination"])
        .arg(out.path().display().to_string())
        .dir(root)
        .run()?;
    let version = chart_version(&read(&root.join(CHART).join("Chart.yaml"))?).unwrap_or_default();
    if !out.path().join(format!("vpay-{version}.tgz")).is_file() {
        return Err(format!(
            "release-dry-run: helm package produced no vpay-{version}.tgz; the workflow pushes that exact filename"
        ));
    }
    say(&format!(
        "release-dry-run: chart packages as vpay-{version}.tgz"
    ));
    say(&format!(
        "release-dry-run: ok — three images built for {platform}, chart checked and packaged."
    ));
    say(
        "release-dry-run: NOT covered: the other architecture, provenance/SBOM,\nrelease-dry-run: push-by-digest, the manifest merge, and cosign signing —\nrelease-dry-run: nor, for the chart, the already-published guard, the\nrelease-dry-run: helm push or its signature. All of those need a registry.",
    );
    Ok(())
}

pub fn dispatch(cmd: &str, root: &Path) -> Option<R> {
    let r = match cmd {
        "helm-check" => helm_check(root),
        "test-alert-rules" => test_alert_rules(root),
        "release-dry-run" => release_dry_run(root),
        _ => return None,
    };
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_name_drops_the_variant_suffix() {
        assert_eq!(guard_name("rails-secret.yaml"), "rails-secret");
        assert_eq!(guard_name("rails-secret.2.yaml"), "rails-secret");
        assert_eq!(guard_name("a.b-c.yaml"), "a.b-c");
    }

    #[test]
    fn the_expected_guards_are_sorted_and_unique() {
        let mut s: Vec<&str> = EXPECTED_GUARDS.to_vec();
        s.sort();
        s.dedup();
        assert_eq!(s, EXPECTED_GUARDS);
    }

    #[test]
    fn a_window_keeps_the_lines_before_each_match() {
        let t = "a\nb\nkind: X\n  name: n\nc\n";
        let w = window_before(t, "  name: n", 2);
        assert!(
            w.contains("kind: X")
                && w.contains("b\n")
                && !w.contains("c\n")
                && !w.starts_with("a\n"),
            "{w:?}"
        );
    }

    #[test]
    fn ranges_run_from_the_start_line_to_the_next_end_line() {
        let t = "x\n  name: s\nmid\n---\nafter\n  name: s\nagain\n---\n";
        assert_eq!(
            ranges(t, "  name: s", "---"),
            "  name: s\nmid\n---\n  name: s\nagain\n---\n"
        );
        assert_eq!(
            from_line_ending("a\nb name: m\nc\n", "name: m"),
            "b name: m\nc\n"
        );
    }

    #[test]
    fn rate_limits_are_read_in_order() {
        let t = "  nginx.ingress.kubernetes.io/limit-rps: \"20\"\nx\n  nginx.ingress.kubernetes.io/limit-rps: \"5\"\n";
        assert_eq!(limit_rps(t), vec![20, 5]);
        assert!(limit_rps("nothing").is_empty());
    }

    #[test]
    fn an_env_entry_needs_its_value_on_the_next_line() {
        let t = "        - name: VPAY_DASHBOARD_SCOPE\n          value: \"dashboard:read\"\n";
        assert!(env_has(t, "VPAY_DASHBOARD_SCOPE", "dashboard:read"));
        assert!(!env_has(t, "VPAY_DASHBOARD_SCOPE", "other"));
    }

    #[test]
    fn a_closed_schema_is_recognised_by_its_message() {
        assert!(refused_as_additional_property(
            "values don't meet the specifications of the schema(s): - at '/vpay': additional properties 'bogus' not allowed"
        ));
        assert!(refused_as_additional_property(
            "Additional property bogus is not allowed"
        ));
        assert!(!refused_as_additional_property("some other failure"));
    }

    #[test]
    fn alerts_and_their_cases_are_read_from_the_rules_and_tests() {
        let rules = "groups:\n- name: g\n  rules:\n  - alert: B\n    expr: 1\n  - alert: A\n";
        assert_eq!(rendered_alerts(rules), vec!["A", "B"]);
        let tests = "tests:\n  - interval: 1m\n    alert_rule_test:\n      - eval_time: 1m\n        alertname: A\n        exp_alerts:\n          - exp_labels:\n              k: v\n      - eval_time: 2m\n        alertname: A\n        exp_alerts: []\n      - eval_time: 1m\n        alertname: B\n        exp_alerts: []\n";
        assert_eq!(tested_alerts(tests), vec!["A", "B"]);
        assert_eq!(cases_of(tests, "A"), (true, true));
        assert_eq!(cases_of(tests, "B"), (false, true));
    }

    #[test]
    fn the_chart_version_stops_at_a_space_or_comment() {
        assert_eq!(
            chart_version("name: vpay\nversion: 0.9.1 # x-release-please-version\n").as_deref(),
            Some("0.9.1")
        );
        assert_eq!(
            chart_version("version: 1.2.3#c\n").as_deref(),
            Some("1.2.3")
        );
    }
}
