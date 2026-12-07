# Phase 01 deferred items

Out-of-scope discoveries logged during execution. Not fixed in the plan that found them.

## From 01-05

- **Type-C summary `product_id` is always 0.** `DeviceSummary::from_typec_port` (`src/summary.rs`, the `product_id: 0` initializer) never reads the partner identity, so a partner with a known PID still renders `VID:PID 05ac:0000` and Devices5 `product_id` stays 0 (e.g. golden `dfp_host_partner`, whose identity now carries `product_id` 4776 after FIX-06). Filling it from `partner.identity.product_id` is a wire-visible value change (Devices5 `product_id`, the `VID:PID` line) outside 01-05's golden expectation list; it belongs in the Phase 2 semantic-change ledger or a later fix.
  - **Resolved in 01-06** (`24b8faa`): `from_typec_port` now sets `product_id` from the partner identity; `dfp_host_partner` reads `VID:PID 05ac:12a8`.
