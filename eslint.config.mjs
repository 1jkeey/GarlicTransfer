// ESLint for the scripts and the tests (npm run lint); src/ is checked by
// TypeScript and src-tauri/ by Clippy.
import js from '@eslint/js';
import globals from 'globals';

export default [
  {
    ignores: [
      'node_modules/**', 'dist/**', 'android/**', 'ios/**', 'poc/**', 'src-tauri/**',
      'build/windows-python/**', 'build/macos-python/**', 'examples/**', 'skin-template/**',
    ],
  },
  js.configs.recommended,
  {
    files: ['**/*.cjs'],
    languageOptions: { ecmaVersion: 2023, sourceType: 'commonjs', globals: { ...globals.node } },
  },
  {
    files: ['**/*.mjs'],
    languageOptions: { ecmaVersion: 2023, sourceType: 'module', globals: { ...globals.node } },
  },
  {
    rules: {
      'no-unused-vars': ['warn', { args: 'none', caughtErrors: 'none' }],
      'no-empty': ['error', { allowEmptyCatch: true }],
      // Byte and protocol parsers match control characters on purpose.
      'no-control-regex': 'off',
      // Habits of the older code.
      'no-useless-escape': 'off',
      'no-regex-spaces': 'off',
      'no-ex-assign': 'off',
      'preserve-caught-error': 'off',
    },
  },
  {
    // The page of the tests; the scripts of the app are checked by TypeScript.
    files: ['tests/fixtures/**/*.js'],
    languageOptions: { ecmaVersion: 2023, sourceType: 'script', globals: { ...globals.browser, ...globals.node } },
  },
];
