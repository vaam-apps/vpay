# vpay: rails, charges and webhooks (4 of 4)

- `Deliveries exhausted in the range`: Deliveries whose retry ladder ran out. Each one is a merchant who did not get an event and needs a person: orange at one.
- `Account-holder lookups by outcome`: GET /v1/account_holders answers per second: found, not_found, unsupported (no rail could answer) and error (a rail or a malformed number). No label carries the number or the name.
- `Callback endpoint checks by state`: What the ensure_callbacks pass found at each rail: present is healthy; created more than once means something deletes the endpoint; drifted, foreign and missing need a person.

Back to the [dashboards](README.md).
