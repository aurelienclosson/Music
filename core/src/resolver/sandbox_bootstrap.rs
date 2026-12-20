//! Pure-ECMAScript QuickJS-NG sandbox bootstrap script and error sanitization helpers.
//!
//! Enforces strict hermetic sandbox invariants inside each isolated QuickJS-NG context:
//! - Freezes `globalThis.location` (non-writable, non-configurable) to
//!   `https://www.youtube.com/watch?v=yt-dlp-wins`.
//! - Provides inert browser placeholders (`window`, `self`, `document`, `navigator`,
//!   `XMLHttpRequest`, no-op `console` and timers) plus pure-JS `structuredClone`, `btoa`, and
//!   `atob` with zero filesystem, network, or OS capabilities.

const ERROR_REASON_MAX_CHARS: usize = 300;

/// Pure-ECMAScript environment bootstrap evaluated inside every isolated QuickJS-NG context.
pub(super) const SANDBOX_BOOTSTRAP: &str = r#"(function () {
  "use strict";
  var ytHref = "https://www.youtube.com/watch?v=yt-dlp-wins";
  var loc = Object.freeze({
    hash: "",
    host: "www.youtube.com",
    hostname: "www.youtube.com",
    href: ytHref,
    origin: "https://www.youtube.com",
    password: "",
    pathname: "/watch",
    port: "",
    protocol: "https:",
    search: "?v=yt-dlp-wins",
    username: "",
    toString: function () { return ytHref; }
  });
  Object.defineProperty(globalThis, "location", {
    value: loc,
    writable: false,
    enumerable: true,
    configurable: false
  });
  globalThis.document = Object.create(null);
  globalThis.navigator = Object.freeze({ userAgent: "Mozilla/5.0" });
  var Xhr = function XMLHttpRequest() {};
  Xhr.prototype = {};
  globalThis.XMLHttpRequest = Xhr;
  var noop = function () {};
  globalThis.console = Object.freeze({ log: noop, warn: noop, error: noop, info: noop, debug: noop });
  globalThis.setTimeout = function () { return 0; };
  globalThis.clearTimeout = noop;
  globalThis.setInterval = function () { return 0; };
  globalThis.clearInterval = noop;
  globalThis.queueMicrotask = noop;

  if (typeof globalThis.structuredClone !== "function") {
    globalThis.structuredClone = function structuredClone(val) {
      var seen = new Map();
      function clone(v) {
        if (v === null || typeof v !== "object") return v;
        if (seen.has(v)) return seen.get(v);
        if (v instanceof Date) return new Date(v.getTime());
        if (v instanceof RegExp) return new RegExp(v.source, v.flags);
        if (Array.isArray(v)) {
          var arr = new Array(v.length);
          seen.set(v, arr);
          for (var i = 0; i < v.length; i++) {
            if (i in v) arr[i] = clone(v[i]);
          }
          return arr;
        }
        if (v instanceof Map) {
          var map = new Map();
          seen.set(v, map);
          v.forEach(function (mv, mk) { map.set(clone(mk), clone(mv)); });
          return map;
        }
        if (v instanceof Set) {
          var set = new Set();
          seen.set(v, set);
          v.forEach(function (sv) { set.add(clone(sv)); });
          return set;
        }
        if (ArrayBuffer.isView(v)) {
          return new v.constructor(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength));
        }
        if (v instanceof ArrayBuffer) {
          return v.slice(0);
        }
        var out = {};
        seen.set(v, out);
        var keys = Object.keys(v);
        for (var k = 0; k < keys.length; k++) {
          var key = keys[k];
          out[key] = clone(v[key]);
        }
        return out;
      }
      return clone(val);
    };
  }

  var b64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  if (typeof globalThis.btoa !== "function") {
    globalThis.btoa = function btoa(input) {
      var str = String(input);
      var out = "";
      for (var i = 0; i < str.length; i += 3) {
        var c1 = str.charCodeAt(i);
        var has2 = i + 1 < str.length;
        var has3 = i + 2 < str.length;
        var c2 = has2 ? str.charCodeAt(i + 1) : 0;
        var c3 = has3 ? str.charCodeAt(i + 2) : 0;
        if (c1 > 255 || c2 > 255 || c3 > 255) {
          throw new Error("InvalidCharacterError: btoa input exceeds Latin1 range");
        }
        var triplet = (c1 << 16) | (c2 << 8) | c3;
        out += b64.charAt((triplet >> 18) & 63);
        out += b64.charAt((triplet >> 12) & 63);
        out += has2 ? b64.charAt((triplet >> 6) & 63) : "=";
        out += has3 ? b64.charAt(triplet & 63) : "=";
      }
      return out;
    };
  }

  if (typeof globalThis.atob !== "function") {
    globalThis.atob = function atob(input) {
      var str = String(input).replace(/[\t\n\f\r ]+/g, "");
      if (str.length % 4 === 0) {
        str = str.replace(/==?$/, "");
      }
      if (str.length % 4 === 1) {
        throw new Error("InvalidCharacterError: invalid base64 length");
      }
      var out = "";
      var buffer = 0;
      var bits = 0;
      for (var i = 0; i < str.length; i++) {
        var idx = b64.indexOf(str.charAt(i));
        if (idx < 0) {
          throw new Error("InvalidCharacterError: invalid base64 character");
        }
        buffer = (buffer << 6) | idx;
        bits += 6;
        if (bits >= 8) {
          bits -= 8;
          out += String.fromCharCode((buffer >> bits) & 255);
        }
      }
      return out;
    };
  }

  globalThis.window = globalThis;
  globalThis.self = globalThis;
})();"#;

/// Helper wrapper instantiating an extracted player script with isolated `this.location`.
pub(super) const INSTANTIATE_RUNNER: &str = r#"(function (code) {
  var fns = { n: null, sig: null };
  Function("_result", code).call({ location: globalThis.location }, fns);
  return fns;
})"#;

/// Collapses control characters/whitespace and bounds JS error messages for safe reporting.
pub(super) fn sanitize_js_error(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_space = true;
    for ch in raw.chars() {
        let normalized = if ch.is_control() || ch.is_whitespace() {
            ' '
        } else {
            ch
        };
        if normalized == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(normalized);
            prev_space = false;
        }
        if out.chars().count() >= ERROR_REASON_MAX_CHARS {
            break;
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "unknown JavaScript error".to_owned()
    } else {
        trimmed.to_owned()
    }
}
