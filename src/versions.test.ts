import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'

const read = (path: string) => readFileSync(path, 'utf8')

test('every file names the same version', () => {
  const version = JSON.parse(read('package.json')).version
  expect(read('src-tauri/Cargo.toml')).toContain(`\nversion = "${version}"\n`)
  expect(JSON.parse(read('src-tauri/tauri.conf.json')).version).toBe(version)
  expect(read('packaging/PKGBUILD')).toContain(`\npkgver=${version}\n`)
  expect(read('packaging/umbriel-settings.metainfo.xml')).toContain(`<release version="${version}"`)
})
