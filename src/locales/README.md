# Interface translations

English is the fallback and is written in the HTML and renderer source. Each
additional language has its own file. To add one:

1. Copy `zh-CN.ts`, set its BCP 47 locale tag and native display name, and
   translate the message values. Omit keys you are leaving in English.
2. Load the file beside the other locale in `../index.html`. The language
   picker uses the registered locale tags and display names.
3. Run `node scripts/backend-texts.cjs`: it copies the few texts that the
   Rust side shows itself (dialogs, notifications). Do it after every change
   to a translation.
4. Run `npm run test:node` and check the language in the app.

For static copy, the keys are the trimmed English text nodes and
`placeholder`, `title`, `aria-label` and `alt` values from the initial HTML.
For dynamic copy, use `uiText('English source')` or a tagged template such as
`` uiText`Could not open ${filename}: ${error.message}` ``. The latter looks up
`Could not open {0}: {1}`, then inserts the original values into the
translated string. Placeholders may be reordered. Keep protocol strings,
paths, names, and raw diagnostic output separate from interface copy.
