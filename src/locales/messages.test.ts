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
  save_needs_manual_edit: true,
  save_guard_failed: true,
  save_read_only: true,
  save_entry_split: true,
  save_list_inline: true,
  list_changed: true,
  list_read_only: true,
  rule_field_unknown: true,
  name_taken: true,
  name_empty: true,
  name_read_only: true,
  display_in_use: true,
  recording_refused: true,
  save_unknown_setting: true,
  save_bad_value: true,
  save_rejected: true,
  save_write_failed: true,
  save_write_failed_partly: true,
  backup_failed: true,
  backup_unreadable: true,
  export_cannot_leave_out: true,
  export_failed: true,
  import_not_an_export: true,
  import_newer: true,
  import_unsafe: true,
  import_too_big: true,
  import_file_unused: true,
  import_changed: true,
  import_over: true,
  import_has_errors: true,
  include_known: true,
  include_unusable: true,
  open_failed: true,
  save_file_changed: true,
  save_old_settings: true,
  save_disabled: true,
  save_needs_trial: true,
  undo_file_changed: true,
  nothing_to_undo: true,
  config_exists: true,
  last_display: true,
  trial_running: true,
  trial_over: true,
  trial_not_reverted: true,
}

test('every message from Rust has a text', () => {
  const messages: Record<string, { title?: string; body?: string }> = en.messages
  for (const code of Object.keys(codes)) {
    expect(messages[code]?.title, code).toBeTruthy()
    expect(messages[code]?.body, code).toBeTruthy()
  }
})
