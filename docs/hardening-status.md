# Hardening status

## Work order 2: duplication and structural debt (December 2026)

This work order removed duplicated tables and logic, typed the application
crate's errors, split the platform facade and shortened the longest code. It
changed no behaviour. Measures are taken on production code in
`crates/app/src` unless noted. "Start" is the work order's reference revision
`3113ad0` and "end" is the branch head after the work.

| Measure | Start | End | Target |
|---|---:|---:|---:|
| Exact 8-line clone share, production Rust | 1.1% | 0.19% (ratchet 0.20%) | ≤ 0.6% |
| String-error signatures | 784 | 248 | ≤ 250 |
| `map_err` closures formatting to text (`map_err(\|e\| format!/to_string/String::from)`) | 573 | 156 | ≤ 200 |
| `global::<` occurrences | 1,678 | 131 | ≤ 900 |
| `ModelRc::new(VecModel::from(…))` | 95 | 1 | ≤ 20 |
| `platform/mod.rs` | 1,174 lines | about 190 lines, one stub | ≤ 250, no bodies |
| `cfg!(target_os` outside `platform/` | 28 | 0 | 0 |
| `target_os` conditionals outside `platform/` | 51 | 115 (allow-listed) | ≤ 20 |
| Largest production file | 1,923 lines | 891 lines | ≤ 900 |
| Production functions of 140 lines or more | 17 | 0 | 0 |
| Functions with two or more `bool` parameters | 21 | 1 (macOS) | 0 |
| Test functions over 150 lines | 11 | 0 | 0 |
| Discarded results (`let _ =`) without a comment | 342 discards | 89 of about 360 | — |

The `target_os` count rose during earlier work (132 at this work order's
baseline) because ports added code. The remaining sites gate macOS and Linux
document-opening, recent-documents, IME and plugin paths. They are left for the
deferred macOS work, and the boundary ratchet keeps them from growing.

Every production repeating timer is a `RepeatingTimer`. Debug builds count the
running ones; the debug dump shows the count, and the headless glue test checks
that it returns to its idle value after auxiliary windows close and after
playback stops.
