# Credentials and redaction

- `toString()` is overridden on every type holding a session URL, session secret or intent secret: `[N chars redacted]`.
- No `print`, `debugPrint` or `log` call in `lib/`. `test/no_logging_test.dart` reads the source and fails on one, qualified calls (`developer.log(…)`) included.
- The pigeon-generated channel types redact too. `ShowCheckoutRequest` holds the session URL, whose fragment is the `client_secret`, and pigeon's generated `toString` renders it verbatim. None of the four generated copies (Dart, Kotlin, two Swift) is committed. `cargo xtask gen-pigeon` (after `flutter pub get`) runs pigeon, swaps in redacting members and refuses to write a file that still renders the URL. Run it before any analyze, test or native build. `test/messages_redaction_test.dart` covers the Dart copy.
- `BrowserClient` refuses a non-`https` base URL unless `allowInsecureBaseUrl` is passed.

Back to the [package](../README.md).
