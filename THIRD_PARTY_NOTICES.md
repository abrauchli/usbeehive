# Third-party notices

usbeehive ships code ported from, and tables cross-checked against, other
projects. This file records each one and the licence it carries.

## edid-decode (v4l-utils)

`src/edid/formulas.rs` is a port of `calc_gtf_mode` and `calc_cvt_mode` from
`utils/edid-decode/calc-gtf-cvt.cpp` in v4l-utils, commit
`f341ed8e3742118a86619e5f499017db2de30d94` (by way of WhatCable's Swift port,
see below).

`src/edid/base_block.rs` and `src/edid/established.rs` carry byte layouts,
offsets and threshold values ported from `utils/edid-decode/parse-base-block.cpp`
at the same commit: the base-block descriptor decode (Established Timings
I/II/III, Standard Timings, Detailed Timing Descriptors, the 0xFD Display
Range Limits and 0xF8 CVT 3-byte code descriptors), and the
`established_timings3_dmt_ids[]` table (the 44 DMT ids Established Timings
III's bitmap indexes).

`src/edid/cta.rs` carries the CTA-861 extension block layout ported from
`utils/edid-decode/parse-cta-block.cpp` at the same commit (`parse_cta_block`,
`cta_block`, `cta_svd` and the embedded DisplayID Type VII, VIII and X video
timing data blocks). `src/edid/displayid.rs` and `src/edid/displayid_timing.rs`
carry the DisplayID section walk and the Type I to X timing record layouts
ported from `utils/edid-decode/parse-displayid-block.cpp` at the same commit.

The five non-DMT rows of `src/edid/established.rs` (two IBM 720x400 modes,
Apple 640x480@67, Apple 832x624@75 and Apple 1152x870@75) carry
h_total/v_total/pixel-clock figures for those named hardware standards,
verified upstream against edid-decode's own printed output.

Copyright lines from the header of `calc-gtf-cvt.cpp`:

    Copyright 2006-2012 Red Hat, Inc.
    Copyright 2018-2021 Cisco Systems, Inc. and/or its affiliates. All rights reserved.

    Author: Adam Jackson <ajax@nwnk.net>
    Maintainer: Hans Verkuil <hverkuil+cisco@kernel.org>

Licence (`utils/edid-decode/LICENSE`, SPDX-License-Identifier: MIT), reproduced
verbatim:

    Copyright 2006-2012 Red Hat, Inc.
    Copyright 2018-2024 Cisco Systems, Inc. and/or its affiliates. All rights reserved.

    Permission is hereby granted, free of charge, to any person obtaining a
    copy of this software and associated documentation files (the "Software"),
    to deal in the Software without restriction, including without limitation
    on the rights to use, copy, modify, merge, publish, distribute, sub
    license, and/or sell copies of the Software, and to permit persons to whom
    the Software is furnished to do so, subject to the following conditions:

    The above copyright notice and this permission notice (including the next
    paragraph) shall be included in all copies or substantial portions of the
    Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NON-INFRINGEMENT.  IN NO EVENT SHALL
    THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
    IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
    CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## VESA DMT and CTA-861 timing tables

The DMT and VIC timing tables in `src/edid/tables.rs` are generated from
WhatCable's `data/edid-timings/vesa-dmt.csv` and `cta-861-vic.csv` (commit
`96c118e2`, MIT). Upstream transcribed them from the VESA Display Monitor
Timing Standard v1.0 Rev 13 and ANSI/CTA-861-H and cross-checked them
numerically against edid-decode and the Linux kernel's `drm_edid.c` only; no
table or code was copied from either.

## WhatCable

The `src/edid/` parsers (`mod.rs`, `mode.rs`, `walker.rs`, `base_block.rs`,
`established.rs`, `formulas.rs`, `tables.rs`, `cta.rs`, `displayid.rs`,
`displayid_timing.rs`) are a Rust port of WhatCable's Swift parsers under
`Sources/WhatCableCore/Display/` at commit `96c118e2`
(<https://github.com/darrylmorley/whatcable>), MIT, Copyright (c) 2026 Darryl
Morley. Their unit-test vectors are ported from WhatCable's
`Tests/WhatCableCoreTests/` (MIT); the EDID hex vectors in
`src/edid/test_vectors.rs` come from `EDIDInfoTests.swift` and
`EDIDDisplayIDTimingDecoderTests.swift` there, several of them edid-decode's
own MIT test data (serial bytes zeroed); `tests/fixture_builder.rs`
`studio_display_edid()` copies the Studio Display vector for the golden
tests. usbeehive as a whole is a Linux port of
WhatCable; see `README.md`.
