# EJS solver bundles

`lib.min.js` and `core.min.js` are the generated bundles of [yt-dlp/ejs](https://github.com/yt-dlp/ejs)
(`yt-dlp-ejs` 0.8.0, SPDX `Unlicense`). `lib.min.js` embeds meriyah (ISC) and astring; their license
notices are kept in the file header, as the files were generated. They are embedded in the app so every
platform has the same solver without a manual copy; the app writes them to its data directory when they
are not there yet. Replace both files together when updating the solver.

sha256: `core.min.js` 18da6ce0758b416e7ae645084f4f8801f9f9d59d6c477c05eaa0ff94ebd8cc00,
`lib.min.js` c55987fe697e5b9ee18830163f7af85327e9bb5c3e674b969d38c8d205eaa577.
