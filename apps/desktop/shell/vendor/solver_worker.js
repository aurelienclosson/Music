// Seaow Music challenge worker, appended after the yt-dlp-ejs bundles (vendor/ytdlpejs: Unlicense, with
// meriyah under ISC and astring under MIT) by native.rs. It runs in Deno with no permission at all:
// it only reads lines on stdin and answers on stdout.
//
// YouTube protects the stream addresses with two small functions hidden in its player script (one
// for the signature, one for the `n` parameter). `load` prepares them once per player script (about
// half a second); `solve` then answers in a few milliseconds, which is what makes a track start at once.
//
//   {"op":"load","player":"<id>","code":"<player script>"}   ->  {"ok":true}
//   {"op":"solve","player":"<id>","sig":["…"],"n":["…"]}     ->  {"ok":true,"sig":{"…":"…"},"n":{"…":"…"}}
//
// Any failure is {"ok":false,"error":"…"}.

const players = new Map();
const encoder = new TextEncoder();
const reply = (message) => Deno.stdout.writeSync(encoder.encode(JSON.stringify(message) + "\n"));

function load(id, code) {
  const prepared = jsc({ type: "player", player: code, requests: [], output_preprocessed: true }).preprocessed_player;
  const functions = { n: null, sig: null };
  Function("_result", prepared)(functions);
  if (!functions.n && !functions.sig) throw new Error("no function found in the player script");
  players.set(id, functions);
  // Only the latest players are worth keeping.
  while (players.size > 2) players.delete(players.keys().next().value);
}

function solve(id, kind, challenges) {
  const run = players.get(id)?.[kind];
  if (!run) throw new Error(`no ${kind} function`);
  return Object.fromEntries((challenges ?? []).map((c) => [c, run(c)]));
}

function handle(line) {
  try {
    const request = JSON.parse(line);
    if (request.op === "load") {
      load(request.player, request.code);
      return reply({ ok: true });
    }
    if (request.op === "solve") {
      if (!players.has(request.player)) return reply({ ok: false, error: "unknown player" });
      return reply({ ok: true, sig: solve(request.player, "sig", request.sig), n: solve(request.player, "n", request.n) });
    }
    reply({ ok: false, error: "unknown operation" });
  } catch (e) {
    reply({ ok: false, error: String(e && e.message ? e.message : e).slice(0, 300) });
  }
}

const decoder = new TextDecoder();
let pending = "";
for await (const chunk of Deno.stdin.readable) {
  pending += decoder.decode(chunk, { stream: true });
  let end;
  while ((end = pending.indexOf("\n")) >= 0) {
    const line = pending.slice(0, end);
    pending = pending.slice(end + 1);
    if (line.trim()) handle(line);
  }
}
