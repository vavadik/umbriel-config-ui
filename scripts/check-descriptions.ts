// Compares descriptions/en.toml with the installed Umbriel. Reports only: a new Umbriel release must not block the app.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { parse } from 'smol-toml'
import type { Schema } from '@/bindings/Schema'
import { describedPaths, isContainer, NAME } from '../src/lib/schema-path.ts'

const text = readFileSync(new URL('../descriptions/en.toml', import.meta.url), 'utf8')
const described = new Set(Object.keys(parse(text)))
const output = execFileSync('umbriel', ['config', 'schema', '--json'], { encoding: 'utf8', maxBuffer: 1 << 26 })
const schema = JSON.parse(output) as Schema

const paths = schema.options.map((option) => option.path)
// The user chooses the names, so there is nothing to describe.
const needed = schema.options.filter((option) => !isContainer(option) && !option.path.endsWith(NAME))
const missing = needed.map((option) => option.path).filter((path) => !describedPaths(path).some((path) => described.has(path)))
const used = new Set(paths.flatMap(describedPaths))
const obsolete = [...described].filter((path) => !used.has(path))

for (const path of missing) console.log(`missing   ${path}`)
for (const path of obsolete) console.log(`obsolete  ${path}`)
console.log(`Umbriel ${schema.version}: ${missing.length} missing, ${obsolete.length} obsolete`)
