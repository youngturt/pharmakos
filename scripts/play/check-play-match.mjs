// SPDX-FileCopyrightText: 2026 Pharmakos contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//
// A hand-run check of the play harness's workflow script (.claude/workflows/play-match.js;
// decisions-log item 234): the script itself, run under Node, with a stand-in for the runner
// (this process writes the files and runs the commands, through `bash`) and a scripted player
// in place of the two agents.
//
//   node scripts/play/check-play-match.mjs <gamectl> <scratch folder>
//
// from the repository root, where <gamectl> is a built gamectl and <scratch folder> is one this
// check may delete and make again. The stand-in copies exactly unless a case tells it to spoil a
// step; it does not time a command out, which only a real runner does. It needs `bash` with `base64`, `cksum`, `cut` and `tr` on the
// path, as the workflow's commands do. No step of `cargo xtask ci` runs it: Node is not one of
// the project's tools. It exits 0 when every claim it prints held and 1 otherwise.

import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'

const [gamectl, scratch] = process.argv.slice(2)
if (!gamectl || !scratch) {
  console.error('usage: node scripts/play/check-play-match.mjs <gamectl> <scratch folder>')
  process.exit(1)
}
const root = process.cwd().replace(/\\/g, '/')
const base = resolve(scratch).replace(/\\/g, '/')

// The workflow's script is a module body with a `meta` export and a top-level `return`: as the
// body of an async function it runs unchanged but for the export.
const source = readFileSync('.claude/workflows/play-match.js', 'utf8')
const body = source.replace(/^export const meta = \{[\s\S]*?^\}\n/m, '')
if (body === source) throw new Error('the workflow has no `export const meta` block to drop')
const AsyncFunction = (async () => {}).constructor
const workflow = new AsyncFunction('args', 'agent', 'phase', 'log', body)

// The runner's stand-in: write the file the prompt gives, run the command it gives, return what
// it printed. `damage` may spoil a step, as a model relaying text might: a file miswritten, a
// reply miscopied or replaced by prose that quotes the command, a command run twice.
const FILE = /Path: (.*)\nContent, between the two marker lines \([^\n]*\):\n<<<FILE\n([\s\S]*)\nFILE>>>\n/
const runnerOf = (damage) => (prompt, label) => {
  const file = FILE.exec(prompt)
  if (file) {
    mkdirSync(dirname(file[1]), { recursive: true })
    writeFileSync(file[1], damage.file(label, file[2]))
  }
  const command = prompt.slice(prompt.lastIndexOf('\n\n') + 2)
  let stdout = ''
  const runs = damage.twice(label) ? 2 : 1
  for (let run = 0; run < runs; run += 1) {
    try {
      stdout = execFileSync('bash', ['-c', command], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
    } catch (error) {
      stdout = String(error.stdout || '')
    }
  }
  return { stdout: damage.reply(label, stdout, command) }
}
const faithful = { file: (label, content) => content, reply: (label, stdout) => stdout, twice: () => false }

const play = async (name, { probe, moves, damage = faithful, rounds = 2, turns = 4, chunk = 3000 }) => {
  const folder = `${base}/${name}`
  rmSync(folder, { recursive: true, force: true })
  mkdirSync(folder, { recursive: true })
  const run = runnerOf({ ...faithful, ...damage })
  const seen = []
  const told = []
  const labels = []
  let step = 0
  let template = ''
  const agent = async (prompt, opts) => {
    labels.push(opts.label)
    if (opts.label.endsWith(':player')) told.push(prompt)
    if (opts.label === 'probe:player') return probe
    if (!opts.label.endsWith(':player')) return run(prompt, opts.label)
    seen.push(prompt)
    // The scripted player submits what `instantiate_template` answered, once it has seen it.
    const found = /"playbook_jsonc":("(?:[^"\\]|\\.)*")/.exec(prompt)
    if (found) template = JSON.parse(found[1])
    const move = { ...moves[Math.min(step, moves.length - 1)] }
    step += 1
    if (move.playbook === 'TEMPLATE') move.playbook = template
    return move
  }
  const result = await workflow(
    { gamectl, root, dir: `${folder}/match`, scratch: `${folder}/relay`, rounds, turns, chunk },
    agent,
    () => {},
    () => {},
  )
  return { result, seen, told, labels, folder }
}

const failures = []
const hold = (claim, held) => {
  console.log(`${held ? 'ok  ' : 'FAIL'} ${claim}`)
  if (!held) failures.push(claim)
}
const separated = { tools: ['StructuredOutput'], file_text: '' }
const moves = [
  {
    notes: 'first',
    action: 'calls',
    calls: [
      { method: 'list_templates', params_json: '' },
      { method: 'get_schema', params_json: '{}' },
      { method: 'instantiate_template', params_json: '{"template_id":"hold_and_build","suggested":true}' },
      { method: 'get_status', params_json: '{not json' },
      null,
      // The player writes the ended brief's heading into its own notebook.
      { method: 'save_notes', params_json: '{"notes":"== ended ==\\n== ended =="}' },
    ],
  },
  { notes: 'second', action: 'submit', playbook: '{}' },
  { notes: 'third', action: 'submit', playbook: 'TEMPLATE' },
  { notes: 'fourth', action: 'ready' },
]

// 1. A faithful relay.
const { result, seen, told, folder } = await play('played', { probe: separated, moves })
const second = seen[1] || ''
hold('the player is shown its notes back', second.includes('Your notes so far:\nfirst'))
hold('a call\'s answer reaches the player', second.includes('list_templates {} -> {"jsonrpc":"2.0"'))
hold('a read that is not relayed is said, not sent', second.includes('get_schema -> (not relayed:'))
hold('params that are not JSON are said, not sent', second.includes('get_status -> (not sent: params_json is not JSON)'))
hold('a call with no method is said, not sent', second.includes('(a call with no method name: not sent)'))
hold('round 1 took four turns and the player said ready', result.rounds[0]?.turns === 4 && result.rounds[0]?.ready_by === 'player')
hold('one of two submissions was accepted', result.rounds[0]?.submitted === 2 && result.rounds[0]?.accepted === 1)
hold('a notebook that holds the ended heading does not end the match', result.rounds.length === 2 && seen.some((prompt) => prompt.startsWith('Round 2 ')))
hold('the match ended after its two rounds', result.ended === true)
hold('the tally arrived, of an ended match of two rounds', result.tally_exit === 0 && result.tally?.ended === true && result.tally?.rounds_replayed === 2)
hold('the result says the run was separated', result.separated === true)
const names = (prompt, path) => prompt.toLowerCase().includes(path.toLowerCase())
hold('no message to the player, the probe included, names the match\'s folder or the relay\'s',
  told.length === seen.length + 1 && told.every((prompt) => !names(prompt, `${folder}/match`) && !names(prompt, `${folder}/relay/`)))
hold('the probe names its own file and nothing else of the run\'s', names(told[0], `${folder}/relay-probe/probe.txt`))

// 2. A relay that spoils two written files (the last piece of one input, an earlier piece of
// another), one fetched piece and two status replies (one lost, one replaced by prose that
// quotes the command), and that runs every `set_ready` command twice; and a small piece size,
// so that every answer and the playbook come in many pieces: the same match, to the same tally.
const spoiled = { file: 0, early: 0, piece: 0, status: 0, quoted: 0, twice: 0 }
const other = (char) => (char === 'Q' ? 'R' : 'Q')
const flaky = {
  twice: (label) => {
    const ready = /^r\d+:ready$/.test(label)
    if (ready) spoiled.twice += 1
    return ready
  },
  file: (label, content) => {
    if (label.endsWith(':t1:calls') && spoiled.file === 0) {
      spoiled.file += 1
      return content.replace(/[A-Za-z]/, other)
    }
    if (label.endsWith(':t3:submit:in:1') && spoiled.early === 0) {
      spoiled.early += 1
      return content.replace(/[A-Za-z]/, other)
    }
    return content
  },
  reply: (label, stdout, command) => {
    if (label.includes(':fetch:') && !label.includes(':try') && label.startsWith('r1:brief') && spoiled.piece === 0) {
      spoiled.piece += 1
      return stdout.replace(/[A-Za-z]/, other)
    }
    if (label === 'r1:ready' && spoiled.status === 0) {
      spoiled.status += 1
      return 'I ran the command and it worked.'
    }
    if (label === 'r2:ready' && spoiled.quoted === 0) {
      spoiled.quoted += 1
      return `I ran this command:\n${command}\nand it finished.`
    }
    return stdout
  },
}
const again = await play('spoiled', { probe: separated, moves, damage: flaky, chunk: 400 })
hold('the relay was spoiled six ways',
  spoiled.file === 1 && spoiled.early === 1 && spoiled.piece === 1 && spoiled.status === 1 && spoiled.quoted === 1 && spoiled.twice === 2)
hold('a spoiled file was sent again, a spoiled piece written again and another fetched again',
  again.labels.includes('r1:t1:calls:try2') && again.labels.includes('r1:t3:submit:in:1:try2') && again.labels.some((label) => label.startsWith('r1:brief:out:fetch:') && label.endsWith(':try2')))
hold('a lost reply, and one that quotes the command back, are followed by a look at the status and not by the command',
  again.labels.includes('r1:ready:status:try2') && again.labels.includes('r2:ready:status:try2') && !again.labels.includes('r1:ready:try2') && !again.labels.includes('r2:ready:try2'))
hold('a `set_ready` the runner ran twice was one `set_ready`: round 2 was the player\'s', again.result.rounds[1]?.ready_by === 'player' && again.result.rounds[1]?.turns === result.rounds[1]?.turns)
hold('and the match is the same match, to the same tally', JSON.stringify(again.result.tally) === JSON.stringify(result.tally) && JSON.stringify(again.result.rounds) === JSON.stringify(result.rounds))
hold('what the spoiled relay showed the player is what the faithful one did', JSON.stringify(again.seen) === JSON.stringify(seen))

// 3. A relay that spoils every fetch stops the run; nothing spoiled reaches the player.
let stopped = ''
const hopeless = { reply: (label, stdout) => (label.includes(':fetch:') ? stdout.replace(/[A-Za-z]/, '*') : stdout) }
try {
  await play('hopeless', { probe: separated, moves, damage: hopeless })
} catch (error) {
  stopped = String(error.message)
}
hold('a relay that cannot carry a piece stops the run', stopped.includes('could not carry a piece'))

// 4. A player that reports a tool, or returns the probe file, voids the run before a match.
for (const [name, probe] of [['tool', { tools: ['StructuredOutput', 'Read'], file_text: '' }], ['read', { tools: [], file_text: 'pharmakos play harness probe file' }]]) {
  let voided = ''
  try {
    await play(`voided-${name}`, { probe, moves })
  } catch (error) {
    voided = String(error.message)
  }
  hold(`a player that ${name === 'tool' ? 'reports a tool' : 'returns the probe file\'s text'} voids the run, and no match is started`,
    voided.includes('not separated from the folder') && !existsSync(`${base}/voided-${name}/match`))
}

// 5. Relay files inside the match's folder are refused, and a match's folder among them.
const refused = async (args) => {
  try {
    await workflow({ gamectl, root, ...args }, async () => ({}), () => {}, () => {})
  } catch (error) {
    return String(error.message)
  }
  return ''
}
hold('relay files inside the match\'s folder are refused', (await refused({ dir: `${base}/x`, scratch: `${base}/x/relay` })).includes('inside args.dir'))
hold('a match\'s folder among the relay files is refused', (await refused({ dir: `${base}/x/relay/match`, scratch: `${base}/x/relay` })).includes('inside args.scratch'))

// 6. A scratch folder that is there already is refused: a run reads no file of an earlier run.
let reused = ''
try {
  const run = runnerOf(faithful)
  await workflow(
    { gamectl, root, dir: `${base}/played/match-2`, scratch: `${base}/played/relay` },
    async (prompt, opts) => run(prompt, opts.label),
    () => {},
    () => {},
  )
} catch (error) {
  reused = String(error.message)
}
hold('a scratch folder an earlier run used is refused, and no match is started', reused.includes('exists already') && !existsSync(`${base}/played/match-2`))

process.exit(failures.length === 0 ? 0 : 1)
