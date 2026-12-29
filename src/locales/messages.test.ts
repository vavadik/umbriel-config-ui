import type { MessageCode } from '@/bindings/MessageCode'
import en from '@/locales/en.json'

// The type makes a new code in Rust fail the type check until it is listed here.
const codes: Record<MessageCode, true> = {
  umbriel_not_installed: true,
  umbriel_not_running: true,
  umbriel_timed_out: true,
  umbriel_failed: true,
  umbriel_bad_output: true,
  config_unreadable: true,
  settings_not_saved: true,
}

test('every message from Rust has a text', () => {
  const messages: Record<string, { title?: string; body?: string }> = en.messages
  for (const code of Object.keys(codes)) {
    expect(messages[code]?.title, code).toBeTruthy()
    expect(messages[code]?.body, code).toBeTruthy()
  }
})
