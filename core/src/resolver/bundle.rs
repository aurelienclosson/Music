//! Sandboxed JavaScript challenge solver bundle and pure-ECMAScript environment bootstrap.
//!
//! Owns the embedded `yt-dlp/ejs` AST extractor (`vendor/yt_solver_lib.js` and
//! `vendor/yt_solver_core.js`) and enforces strict sandbox isolation invariants:
//! - `globalThis.location` is mocked exclusively to `https://www.youtube.com/watch?v=yt-dlp-wins`
//!   without mutating any host WebView location or exposing OS, filesystem, or network globals.
//! - Only pure ECMAScript intrinsics and deterministic shims (`structuredClone`, `atob`, `btoa`,
//!   inert DOM placeholders) are visible inside preprocessed YouTube player scripts.

/// Embedded `meriyah` + `astring` AST parser/codegen library (`Unlicense` / `ISC` / `MIT`).
pub const WEB_SOLVER_LIB: &str = include_str!("vendor/yt_solver_lib.js");

/// Embedded `yt-dlp/ejs` YouTube challenge AST extractor (`Unlicense`).
pub const WEB_SOLVER_JSC: &str = include_str!("vendor/yt_solver_core.js");

/// Closure-local sandbox preamble spliced into every preprocessed YouTube player script so that
/// `window`, `self`, `globalThis`, and `location` resolve to an isolated YouTube watch URL
/// without mutating or reading non-whitelisted host globals.
pub const SANDBOX_PREAMBLE: &str = r#"var __yt_real = Function("return this")(); var location = typeof URL !== "undefined" ? new URL("https://www.youtube.com/watch?v=yt-dlp-wins") : { hash: "", host: "www.youtube.com", hostname: "www.youtube.com", href: "https://www.youtube.com/watch?v=yt-dlp-wins", origin: "https://www.youtube.com", password: "", pathname: "/watch", port: "", protocol: "https:", search: "?v=yt-dlp-wins", username: "", toString: function() { return "https://www.youtube.com/watch?v=yt-dlp-wins"; } }; var document = {}; var navigator = { userAgent: "Mozilla/5.0" }; var XMLHttpRequest = function(){}; XMLHttpRequest.prototype = {}; var globalThis = {}; var __yt_names = ["Object","Array","String","Number","Boolean","Function","Symbol","BigInt","Math","Date","RegExp","Error","TypeError","RangeError","SyntaxError","URIError","EvalError","ReferenceError","Map","Set","WeakMap","WeakSet","Promise","Proxy","Reflect","JSON","Intl","ArrayBuffer","SharedArrayBuffer","Atomics","DataView","Int8Array","Uint8Array","Uint8ClampedArray","Int16Array","Uint16Array","Int32Array","Uint32Array","Float32Array","Float64Array","BigInt64Array","BigUint64Array","encodeURI","encodeURIComponent","decodeURI","decodeURIComponent","escape","unescape","isNaN","isFinite","parseInt","parseFloat","NaN","Infinity","undefined","URL","URLSearchParams","TextEncoder","TextDecoder","console"]; for (var __i = 0; __i < __yt_names.length; __i++) { var __k = __yt_names[__i]; if (__k in __yt_real) { globalThis[__k] = __yt_real[__k]; } } var __yt_fns = ["setTimeout","clearTimeout","setInterval","clearInterval","atob","btoa","queueMicrotask","structuredClone"]; for (var __j = 0; __j < __yt_fns.length; __j++) { var __fk = __yt_fns[__j]; if (typeof __yt_real[__fk] === "function") { globalThis[__fk] = __yt_real[__fk].bind(__yt_real); } } globalThis["location"] = location; globalThis["document"] = document; globalThis["navigator"] = navigator; globalThis["XMLHttpRequest"] = XMLHttpRequest; globalThis.self = globalThis; globalThis.window = globalThis; globalThis.globalThis = globalThis; var window = globalThis; var self = globalThis;"#;

const EJS_PRELUDE: &str = r#"var __ejs_mods = (typeof lib !== "undefined" && lib && lib.lib) ? lib.lib : (typeof lib !== "undefined" ? lib : {});
var require = function(name) {
  if (__ejs_mods && Object.prototype.hasOwnProperty.call(__ejs_mods, name)) return __ejs_mods[name];
  throw new Error("Unknown module: " + name);
};
Object.assign(globalThis, __ejs_mods);"#;

const EJS_UNWRAP: &str = r#"if (typeof jsc === "object" && jsc && typeof jsc.default === "function") { jsc = jsc.default; }"#;

/// Pure-ECMAScript environment bootstrap evaluated inside isolated `boa_engine::Context` realms.
///
/// Installs a frozen `globalThis.location` (`https://www.youtube.com/watch?v=yt-dlp-wins`),
/// inert browser placeholders (`window`, `self`, `document`, `navigator`, `XMLHttpRequest`,
/// `console`, no-op timers), and deterministic pure-JS `structuredClone`, `atob`, and `btoa`
/// helpers with zero filesystem, network, or OS capabilities.
#[cfg(feature = "js_solver")]
pub(crate) const BOA_SANDBOX_BOOTSTRAP: &str = r#"(function () {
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

/// Builds the self-contained JavaScript challenge solver bundle (`lib` + `jsc`) with
/// [`SANDBOX_PREAMBLE`] injected so preprocessed player scripts never mutate `globalThis.location`.
pub fn web_solver_bundle() -> String {
    let core = if let Some(start) = WEB_SOLVER_JSC.find("w=(0,v.parse)(`") {
        if let Some(rel_end) = WEB_SOLVER_JSC[start..].find("`).body;") {
            let end = start + rel_end + "`).body;".len();
            format!(
                "{}w=(0,v.parse)('{SANDBOX_PREAMBLE}').body;{}",
                &WEB_SOLVER_JSC[..start],
                &WEB_SOLVER_JSC[end..]
            )
        } else {
            WEB_SOLVER_JSC.to_owned()
        }
    } else if let (Some(start), Some(end)) =
        (WEB_SOLVER_JSC.find("const l=e.parse('"), WEB_SOLVER_JSC.find("').body;"))
    {
        format!(
            "{}const l=e.parse('{SANDBOX_PREAMBLE}').body;{}",
            &WEB_SOLVER_JSC[..start],
            &WEB_SOLVER_JSC[end + "').body;".len()..]
        )
    } else {
        WEB_SOLVER_JSC.to_owned()
    };

    let core = core
        .replace(
            "return Function(\"_result\",e)(r),r",
            "return Function(\"_result\",e).call({location:{hostname:\"www.youtube.com\",href:\"https://www.youtube.com/watch?v=yt-dlp-wins\"}},r),r",
        )
        .replace(
            "return Function(\"_result\",e)(n),n",
            "return Function(\"_result\",e).call({location:{hostname:\"www.youtube.com\",href:\"https://www.youtube.com/watch?v=yt-dlp-wins\"}},n),n",
        )
        .replace(
            "e.type===\"player\"&&e.output_preprocessed&&(t.preprocessed_player=r)",
            "e.type===\"player\"&&e.output_preprocessed&&(t.preprocessed_player=r,t.functions=n)",
        )
        .replace(
            "e.output_preprocessed&&(o.preprocessed_player=n)",
            "e.output_preprocessed&&(o.preprocessed_player=n,o.functions=t)",
        );

    format!("{WEB_SOLVER_LIB}\n{EJS_PRELUDE}\n{core}\n{EJS_UNWRAP}\n")
}
