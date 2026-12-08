# Phase 8: Live events - Discussion Log

> **Audit trail only.** Decisions are in 08-CONTEXT.md.

**Date:** 2026-12-07
**Mode:** `--auto`, unattended; all gray areas selected and resolved from the design spec and upstream WhatCable logic.
**Areas:** grouping rule, reconnect pairing and settle window, fault data sources, resume suppression, daemon wiring.

Choices made (recommended defaults, all marked inferred in CONTEXT.md): topmost-changed-ancestor grouping over a generic parent map; pairing inside one debounce window via `devnum` change; fault state kept in a `FaultTracker` enabled only in the daemon; clock-gap suspend detection over logind.
