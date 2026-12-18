# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (9/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| The deployment's `/.well-known/vpay-checkout` shapes the sheet: branding, the operator's `allowed_methods` floor (the caller can narrow, never widen), `page_memory`, and a failure to fetch never blocks a payment | ✅ `a_full_document_is_read`, `the_caller_can_narrow_the_floor_but_never_widen_it`, `the_deployments_config_shapes_the_sheet_and_the_operator_floor_wins`, `a_missing_config_never_blocks_the_payment`, `a_number_is_remembered_only_after_the_server_took_it_and_only_when_asked`. Owner: SDK maintainers |
| The deployment (a Helm value), not the calling app, chooses native or in-app on mobile and pop-up or new tab on the web; the defaults are native and pop-up and an unknown value keeps them | ✅ `presentation_defaults_to_native_and_popup_and_ignores_unknown_values`, `the_deployment_can_select_the_in_app_browser_sheet_and_nothing_is_read`, `reads presentation.web ahead of start, from the checkout's well-known document`. Owner: SDK maintainers |
| A redirect rail is never opened from the native sheet: it is listed as unsupported and nothing is confirmed | ✅ `a_redirect_rail_is_never_opened_and_is_reported_unsupported`. Owner: SDK maintainers |
| The wait is the plugin's only network loop: bounded, stopped by Close, and a close after a confirm says a request was already sent | ✅ `the_wait_is_bounded_and_ends_timed_out`, `closing_while_waiting_stops_the_reads_and_says_a_request_was_sent`. Owner: SDK maintainers |
