# Report an error to the user

Each subsystem returns its own error enum instead of `String`. The enum's
`Display` is the text the user sees. Existing examples are `MediaOpenError`,
`SectionError`, `PreferenceStoreError`, `WindowError` and `PlatformError`.

1. Reuse the subsystem's enum when one exists. Otherwise add one beside the
   code, with a variant per cause the caller may need to tell apart:

   ```rust
   /// Why the playback history archive could not be read or written.
   #[derive(Debug)]
   pub(crate) enum HistoryStoreError {
       Io(std::io::Error),
       Json(serde_json::Error),
       UnsupportedVersion(u32),
       InvalidEntries,
   }
   ```

2. Implement `Display` so each variant prints exactly the message the user
   should read, and implement `std::error::Error`. Add `From` impls for the
   source errors so `?` works. A fixed sentence is a `&'static str` variant;
   do not format it at the call site.

3. Before changing a message that users or plugins can see, add a test that
   pins the current text, for example
   `assert_eq!(error.to_string(), "Playback history contains invalid entries")`.

4. At the edge, hand the error to the reporter in the window that owns the
   action: `crate::diagnostics::report(&app, error)` for failures and
   `crate::diagnostics::notice(&app, text)` for information. `report` accepts
   any type with a `From<…> for UserMessage` impl, or the error's text.

A temporary `impl From<YourError> for String` lets callers that still pass
text keep compiling. Remove it once no caller needs it.
