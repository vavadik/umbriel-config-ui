import i18n from '@intlify/eslint-plugin-vue-i18n'
import vue from 'eslint-plugin-vue'
import ts from 'typescript-eslint'

export default [
  { ignores: ['dist', 'node_modules', '.superpowers', 'src-tauri', 'src/bindings', 'src/components/ui'] },
  ...ts.configs.recommended,
  ...vue.configs['flat/recommended'],
  {
    files: ['**/*.vue'],
    languageOptions: { parserOptions: { parser: ts.parser } },
    rules: {
      'vue/multi-word-component-names': ['error', { ignores: ['App'] }],
      // The browser changes these on scroll. Use the Input and Slider components.
      'vue/no-restricted-static-attribute': [
        'error',
        ...['number', 'range'].map((value) => ({
          key: 'type',
          value,
          message: 'The scroll wheel must never change a setting.',
        })),
      ],
      'vue/max-attributes-per-line': 'off',
      'vue/singleline-html-element-content-newline': 'off',
    },
  },
  {
    files: ['src/**/*.vue'],
    plugins: { '@intlify/vue-i18n': i18n },
    rules: {
      '@intlify/vue-i18n/no-raw-text': [
        'error',
        { attributes: { '/.+/': ['title', 'aria-label', 'placeholder', 'alt'] } },
      ],
    },
  },
]
