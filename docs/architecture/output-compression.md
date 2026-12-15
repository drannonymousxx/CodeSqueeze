# Deterministic output compression

`cs-compress` is a host-independent Rust library for making a bounded preview of captured command output. Call `compress(input, Options { format, budget })` with a byte slice, or use the default automatic format and 4,096-byte budget. The result includes the UTF-8 body and structured preservation metadata. Repository source excerpts, tool exit handling and command execution stay outside this library.

## Text formats

- Logs keep recognized severity records, prioritize up to two neighboring runs on either side, and sample both ends of the stream. An exact adjacent run can become one original line and a repetition marker. Similar prefixes alone do not make lines interchangeable.
- Test mode recognizes failure headings, test names, assertion labels, panic locations, result summaries and exit-status lines. It prioritizes failure detail between recognized failure and summary headers. Routine pass records can be omitted when the budget is tight.
- Lint mode groups recognized compiler and linter severity headers with adjacent source locations, excerpts and suggestions. Only exact adjacent diagnostic blocks collapse. Different paths, codes, messages or fixes remain distinct.
- Stack trace mode prioritizes cause headings, exception lines and recognized frames, including project paths. Adjacent identical frames and exact cycles of two to four frames can collapse. Framework frames are never removed solely because their paths look like dependency paths.

Automatic detection recognizes JSON containers, then samples the first 128 text lines for test, trace or lint headers. Unrecognized text uses log handling. Explicit modes are available for mixed output or a format known to the caller.

## JSON

Small valid JSON is returned whole after terminal-safe normalization. Oversized JSON becomes a valid JSON projection with a `$contextsqueeze` envelope, original top-level type and cardinality, omitted-entry count, and source-ordered samples. Samples include their original byte offset in normalized JSON and a path of object keys and zero-based array indices. Values keep their raw numeric spellings and key order. Repeated keys remain separate samples when selected, with different source offsets.

Structured failure fields such as `error`, `exception`, `success: false`, and `status: "failed"` take priority over first and last top-level entries. Diagnostic objects are kept whole when they fit. A large value or container can be represented by an explicit type and size descriptor. Missing samples are not evidence that an error or field is absent. Explicit JSON mode rejects malformed input and nesting beyond 64 levels. Automatic mode treats such input as text and sets `json_fallback`.

## Fidelity and limits

Input is limited to 4 MiB and must be valid UTF-8. The body budget is configurable from 256 to 131,072 UTF-8 bytes, including inserted markers. CRLF and bare carriage returns become LF. Text mode strips complete bounded CSI sequences, including color codes, and escapes other unsafe controls. JSON mode uses JSON escapes for unsafe characters. Safe normalization has a 16 MiB cap.

Text reports distinguish normalized source lines, exact repeats, omitted regions, partial excerpts, and the final omission notice. Segment offsets address the output body. Segment line ranges are one-based and half-open. A literal marker in the original input remains a retained source segment. In JSON, the projection envelope is separate from the raw values it samples.

`items_omitted` counts text lines omitted or incomplete because of the budget, or top-level JSON entries without a complete sampled value. Text repetitions are counted separately in `repeated_lines`. `critical_truncated` means some recognized critical text or a diagnostic JSON region could not be reproduced fully. The original output is the source of truth for unknown formats, dense failures, very long diagnostic regions and deeply nested values. Preserve the original command's exit code separately from this preview.

The library performs no I/O, command execution, file interpretation, inference or telemetry. Retained excerpts can contain secrets already present in the input. Compression is not a secret-redaction filter.

## Preservation and performance

```sh
cargo test --locked -p cs-compress --test preservation
cargo bench --locked -p cs-compress --bench phase11
```

The release benchmark exercises five deterministic fixtures in process. It prints input and output bytes, reduction, median and p95 latency, median throughput and the critical truncation flag. It does not count model tokens. Phase 12 can use the library directly without adding a CLI command or MCP tool.
