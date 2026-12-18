# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (7/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| Dismissal closes the window and invents nothing — on both JavaScript hosts and in Rust | ✅ `closes the window through the host without inventing a result`, `closes the popup without inventing an outcome`, `dismiss_while_idle_is_a_noop_and_sends_nothing` |
| The Rust desktop host's state machine — one window at a time, refuse before launching, one event, no invented signal (T4) | ✅ `a_valid_https_show_launches_the_browser_on_exactly_the_url_it_was_given`, `sheet_and_full_screen_both_open_the_system_browser_once_on_the_url`, `a_second_show_while_one_is_in_flight_is_refused_as_already_open`, `a_show_after_a_dismiss_is_accepted_again`, `dismiss_sends_exactly_one_dismissed_event`, `an_unparseable_url_is_refused_before_the_browser_is_touched`, `a_non_http_scheme_is_refused_as_an_invalid_url`, `an_http_url_is_refused_unless_the_insecure_opt_in_is_set`, `an_http_url_is_opened_when_the_insecure_opt_in_is_set`, `a_browser_that_refuses_to_launch_clears_the_in_flight_slot`, `a_dismiss_after_a_failed_show_sends_nothing` |
