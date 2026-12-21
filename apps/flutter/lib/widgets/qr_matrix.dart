import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';

class _QrVersionSpec {
  const _QrVersionSpec({
    required this.version,
    required this.totalCodewords,
    required this.dataCodewords,
    required this.ecPerBlock,
    required this.blockCount,
    required this.remainderBits,
    required this.alignmentCoords,
  });

  final int version;
  final int totalCodewords;
  final int dataCodewords;
  final int ecPerBlock;
  final int blockCount;
  final int remainderBits;
  final List<int> alignmentCoords;

  int get size => 17 + 4 * version;
  int get maxBytePayload => dataCodewords - 2;
}

/// Pure-Dart ISO/IEC 18004 QR Code Byte-Mode matrix encoder supporting
/// Versions 1–6 at ECC Level M (up to 106 UTF-8 bytes) with GF(256) `0x11D`
/// Reed-Solomon error correction, exact BCH(15,5) format info, multi-block
/// interleaving, and N1–N4 lowest-penalty mask selection.
@immutable
class QrMatrix {
  const QrMatrix._(
    this._modules, {
    required this.version,
    required this.size,
    required this.maskPattern,
  });

  static const int minVersion = 1;
  static const int maxVersion = 6;
  static const int maxPayloadBytes = 106;

  static const List<_QrVersionSpec> _versions = <_QrVersionSpec>[
    _QrVersionSpec(
      version: 1,
      totalCodewords: 26,
      dataCodewords: 16,
      ecPerBlock: 10,
      blockCount: 1,
      remainderBits: 0,
      alignmentCoords: <int>[],
    ),
    _QrVersionSpec(
      version: 2,
      totalCodewords: 44,
      dataCodewords: 28,
      ecPerBlock: 16,
      blockCount: 1,
      remainderBits: 7,
      alignmentCoords: <int>[6, 18],
    ),
    _QrVersionSpec(
      version: 3,
      totalCodewords: 70,
      dataCodewords: 44,
      ecPerBlock: 26,
      blockCount: 1,
      remainderBits: 7,
      alignmentCoords: <int>[6, 22],
    ),
    _QrVersionSpec(
      version: 4,
      totalCodewords: 100,
      dataCodewords: 64,
      ecPerBlock: 18,
      blockCount: 2,
      remainderBits: 7,
      alignmentCoords: <int>[6, 26],
    ),
    _QrVersionSpec(
      version: 5,
      totalCodewords: 134,
      dataCodewords: 86,
      ecPerBlock: 24,
      blockCount: 2,
      remainderBits: 7,
      alignmentCoords: <int>[6, 30],
    ),
    _QrVersionSpec(
      version: 6,
      totalCodewords: 172,
      dataCodewords: 108,
      ecPerBlock: 16,
      blockCount: 4,
      remainderBits: 7,
      alignmentCoords: <int>[6, 34],
    ),
  ];

  static final Uint8List _gfExp = _buildGfExp();
  static final Uint8List _gfLog = _buildGfLog();

  final int version;
  final int size;
  final int maskPattern;
  final List<bool> _modules;

  /// Returns `true` when the module at ([row], [col]) is dark.
  bool moduleAt(int row, int col) {
    RangeError.checkValueInInterval(row, 0, size - 1, 'row');
    RangeError.checkValueInInterval(col, 0, size - 1, 'col');
    return _modules[row * size + col];
  }

  /// Encodes UTF-8 [data] into a Version 1–6 ECC-M QR matrix.
  /// Throws [ArgumentError] when [data] is empty or exceeds [maxPayloadBytes].
  static QrMatrix encode(String data) {
    final result = tryEncode(data);
    if (result == null) {
      throw ArgumentError.value(
        data.length,
        'data',
        'Input must be between 1 and $maxPayloadBytes UTF-8 bytes.',
      );
    }
    return result;
  }

  /// Encodes UTF-8 [data], returning `null` when empty or exceeding 106 bytes.
  static QrMatrix? tryEncode(String data) {
    if (data.isEmpty) {
      return null;
    }
    final payload = Uint8List.fromList(utf8.encode(data));
    if (payload.isEmpty || payload.length > maxPayloadBytes) {
      return null;
    }

    _QrVersionSpec? spec;
    for (final candidate in _versions) {
      if (payload.length <= candidate.maxBytePayload) {
        spec = candidate;
        break;
      }
    }
    if (spec == null) {
      return null;
    }

    final dataCodewords = _buildDataCodewords(payload, spec);
    final interleaved = _interleaveBlocks(dataCodewords, spec);
    final totalBits = spec.totalCodewords * 8 + spec.remainderBits;
    final bitstream = List<bool>.filled(totalBits, false);
    for (var i = 0; i < interleaved.length; i++) {
      final byte = interleaved[i];
      for (var b = 0; b < 8; b++) {
        bitstream[i * 8 + b] = ((byte >> (7 - b)) & 1) != 0;
      }
    }

    final n = spec.size;
    final baseModules = List<bool>.filled(n * n, false);
    final isFunction = List<bool>.filled(n * n, false);
    _placeFunctionPatterns(spec, baseModules, isFunction);
    _placeDataBits(n, bitstream, baseModules, isFunction);

    var bestMask = 0;
    var bestPenalty = 1 << 30;
    List<bool>? bestGrid;

    for (var mask = 0; mask < 8; mask++) {
      final grid = List<bool>.from(baseModules);
      for (var r = 0; r < n; r++) {
        for (var c = 0; c < n; c++) {
          final idx = r * n + c;
          if (!isFunction[idx] && _maskMatches(mask, r, c)) {
            grid[idx] = !grid[idx];
          }
        }
      }
      _writeFormatInfo(n, computeFormatBits(mask), grid);
      final penalty = _evaluatePenalty(n, grid);
      if (penalty < bestPenalty) {
        bestPenalty = penalty;
        bestMask = mask;
        bestGrid = grid;
      }
    }

    return QrMatrix._(
      List<bool>.unmodifiable(bestGrid!),
      version: spec.version,
      size: n,
      maskPattern: bestMask,
    );
  }

  /// Computes the 15-bit BCH format word for ECC Level M (`0b00`) and
  /// [maskPattern] (`0..7`), XORed with the canonical `0x5412` mask.
  static int computeFormatBits(int maskPattern) {
    final data = maskPattern & 0x07;
    var rem = data << 10;
    for (var bit = 14; bit >= 10; bit--) {
      if (((rem >> bit) & 1) != 0) {
        rem ^= 0x537 << (bit - 10);
      }
    }
    return ((data << 10) | rem) ^ 0x5412;
  }

  /// Computes [ecLength] Reed-Solomon error-correction bytes over GF(256)
  /// (`0x11D`) for [data].
  static Uint8List encodeReedSolomon(Uint8List data, int ecLength) {
    var gen = <int>[1];
    for (var i = 0; i < ecLength; i++) {
      final root = _gfExp[i];
      final next = List<int>.filled(gen.length + 1, 0);
      for (var j = 0; j < gen.length; j++) {
        next[j] ^= gen[j];
        next[j + 1] ^= _gfMul(gen[j], root);
      }
      gen = next;
    }

    final rem = Uint8List(data.length + ecLength);
    rem.setRange(0, data.length, data);
    for (var i = 0; i < data.length; i++) {
      final coef = rem[i];
      if (coef != 0) {
        for (var j = 1; j <= ecLength; j++) {
          rem[i + j] ^= _gfMul(gen[j], coef);
        }
      }
    }
    return Uint8List.sublistView(rem, data.length);
  }

  static Uint8List _buildGfExp() {
    final table = Uint8List(512);
    var x = 1;
    for (var i = 0; i < 255; i++) {
      table[i] = x;
      x <<= 1;
      if ((x & 0x100) != 0) {
        x ^= 0x11D;
      }
    }
    for (var i = 255; i < 512; i++) {
      table[i] = table[i - 255];
    }
    return table;
  }

  static Uint8List _buildGfLog() {
    final table = Uint8List(256);
    for (var i = 0; i < 255; i++) {
      table[_gfExp[i]] = i;
    }
    return table;
  }

  static int _gfMul(int a, int b) {
    if (a == 0 || b == 0) {
      return 0;
    }
    return _gfExp[_gfLog[a] + _gfLog[b]];
  }

  static Uint8List _buildDataCodewords(Uint8List payload, _QrVersionSpec spec) {
    final capacityBits = spec.dataCodewords * 8;
    final bits = <int>[];
    void pushBits(int value, int count) {
      for (var i = count - 1; i >= 0; i--) {
        bits.add((value >> i) & 1);
      }
    }

    // Byte-mode indicator (0100) + 8-bit character count + UTF-8 bytes.
    pushBits(0x04, 4);
    pushBits(payload.length, 8);
    for (final b in payload) {
      pushBits(b, 8);
    }

    final terminator = math.min(4, capacityBits - bits.length);
    for (var i = 0; i < terminator; i++) {
      bits.add(0);
    }
    while (bits.length % 8 != 0) {
      bits.add(0);
    }

    final out = Uint8List(spec.dataCodewords);
    final packedCount = bits.length ~/ 8;
    for (var i = 0; i < packedCount; i++) {
      var v = 0;
      for (var b = 0; b < 8; b++) {
        v = (v << 1) | bits[i * 8 + b];
      }
      out[i] = v;
    }
    const padBytes = <int>[0xEC, 0x11];
    for (var i = packedCount; i < spec.dataCodewords; i++) {
      out[i] = padBytes[(i - packedCount) & 1];
    }
    return out;
  }

  static Uint8List _interleaveBlocks(Uint8List data, _QrVersionSpec spec) {
    final blockCount = spec.blockCount;
    final dpb = spec.dataCodewords ~/ blockCount;
    final dataBlocks = <Uint8List>[];
    final ecBlocks = <Uint8List>[];
    for (var b = 0; b < blockCount; b++) {
      final slice = Uint8List.sublistView(data, b * dpb, (b + 1) * dpb);
      dataBlocks.add(slice);
      ecBlocks.add(encodeReedSolomon(slice, spec.ecPerBlock));
    }

    final result = Uint8List(spec.totalCodewords);
    var offset = 0;
    for (var col = 0; col < dpb; col++) {
      for (var b = 0; b < blockCount; b++) {
        result[offset++] = dataBlocks[b][col];
      }
    }
    for (var col = 0; col < spec.ecPerBlock; col++) {
      for (var b = 0; b < blockCount; b++) {
        result[offset++] = ecBlocks[b][col];
      }
    }
    return result;
  }

  static void _placeFunctionPatterns(
    _QrVersionSpec spec,
    List<bool> modules,
    List<bool> isFunction,
  ) {
    final n = spec.size;
    void setFn(int r, int c, bool dark) {
      if (r < 0 || r >= n || c < 0 || c >= n) {
        return;
      }
      final idx = r * n + c;
      modules[idx] = dark;
      isFunction[idx] = true;
    }

    // 3 Finder patterns + 1-module light separators.
    for (final anchor in <List<int>>[
      <int>[0, 0],
      <int>[0, n - 7],
      <int>[n - 7, 0],
    ]) {
      final r0 = anchor[0];
      final c0 = anchor[1];
      for (var dr = -1; dr <= 7; dr++) {
        for (var dc = -1; dc <= 7; dc++) {
          final inFinder = dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6;
          final dark =
              inFinder &&
              (dr == 0 ||
                  dr == 6 ||
                  dc == 0 ||
                  dc == 6 ||
                  (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
          setFn(r0 + dr, c0 + dc, dark);
        }
      }
    }

    // Alignment patterns (V2–V6).
    for (final ar in spec.alignmentCoords) {
      for (final ac in spec.alignmentCoords) {
        if (isFunction[ar * n + ac]) {
          continue;
        }
        for (var dr = -2; dr <= 2; dr++) {
          for (var dc = -2; dc <= 2; dc++) {
            setFn(ar + dr, ac + dc, math.max(dr.abs(), dc.abs()) != 1);
          }
        }
      }
    }

    // Timing patterns.
    for (var i = 8; i <= n - 9; i++) {
      final dark = i.isEven;
      setFn(6, i, dark);
      setFn(i, 6, dark);
    }

    // Reserve format information strips + mandatory dark module.
    for (var i = 0; i <= 8; i++) {
      if (i != 6) {
        setFn(8, i, false);
        setFn(i, 8, false);
      }
    }
    for (var i = 0; i < 8; i++) {
      setFn(8, n - 1 - i, false);
      if (i < 7) {
        setFn(n - 1 - i, 8, false);
      }
    }
    setFn(4 * spec.version + 9, 8, true);
  }

  static void _placeDataBits(
    int n,
    List<bool> bits,
    List<bool> modules,
    List<bool> isFunction,
  ) {
    var col = n - 1;
    var upward = true;
    var bitIndex = 0;
    while (col > 0) {
      if (col == 6) {
        col -= 1;
      }
      for (var step = 0; step < n; step++) {
        final row = upward ? (n - 1 - step) : step;
        for (var dx = 0; dx < 2; dx++) {
          final c = col - dx;
          final idx = row * n + c;
          if (!isFunction[idx]) {
            modules[idx] = bitIndex < bits.length ? bits[bitIndex] : false;
            bitIndex++;
          }
        }
      }
      upward = !upward;
      col -= 2;
    }
  }

  static bool _maskMatches(int mask, int r, int c) {
    switch (mask) {
      case 0:
        return (r + c) % 2 == 0;
      case 1:
        return r % 2 == 0;
      case 2:
        return c % 3 == 0;
      case 3:
        return (r + c) % 3 == 0;
      case 4:
        return ((r ~/ 2) + (c ~/ 3)) % 2 == 0;
      case 5:
        return ((r * c) % 2) + ((r * c) % 3) == 0;
      case 6:
        return (((r * c) % 2) + ((r * c) % 3)) % 2 == 0;
      case 7:
        return (((r + c) % 2) + ((r * c) % 3)) % 2 == 0;
      default:
        return false;
    }
  }

  static void _writeFormatInfo(int n, int formatBits, List<bool> modules) {
    const copy1Rows = <int>[8, 8, 8, 8, 8, 8, 8, 8, 7, 5, 4, 3, 2, 1, 0];
    const copy1Cols = <int>[0, 1, 2, 3, 4, 5, 7, 8, 8, 8, 8, 8, 8, 8, 8];
    for (var i = 0; i < 15; i++) {
      final dark = ((formatBits >> (14 - i)) & 1) != 0;
      modules[copy1Rows[i] * n + copy1Cols[i]] = dark;
      if (i < 7) {
        modules[(n - 1 - i) * n + 8] = dark;
      } else {
        modules[8 * n + (n - 15 + i)] = dark;
      }
    }
  }

  static int _evaluatePenalty(int n, List<bool> modules) {
    var penalty = 0;
    var darkCount = 0;

    // N1 (horizontal & vertical runs >= 5) + N3 (finder-like 1:1:3:1:1 patterns).
    for (var i = 0; i < n; i++) {
      var runRow = 1;
      var runCol = 1;
      for (var j = 0; j < n; j++) {
        final rowCell = modules[i * n + j];
        if (rowCell) {
          darkCount++;
        }
        if (j > 0) {
          if (rowCell == modules[i * n + (j - 1)]) {
            runRow++;
          } else {
            if (runRow >= 5) {
              penalty += 3 + (runRow - 5);
            }
            runRow = 1;
          }
          if (modules[j * n + i] == modules[(j - 1) * n + i]) {
            runCol++;
          } else {
            if (runCol >= 5) {
              penalty += 3 + (runCol - 5);
            }
            runCol = 1;
          }
        }
      }
      if (runRow >= 5) {
        penalty += 3 + (runRow - 5);
      }
      if (runCol >= 5) {
        penalty += 3 + (runCol - 5);
      }

      for (var j = 0; j <= n - 11; j++) {
        if (_matchesFinderLike(modules, i * n + j, 1)) {
          penalty += 40;
        }
        if (_matchesFinderLike(modules, j * n + i, n)) {
          penalty += 40;
        }
      }
    }

    // N2: 2x2 same-color blocks.
    for (var r = 0; r < n - 1; r++) {
      for (var c = 0; c < n - 1; c++) {
        final v = modules[r * n + c];
        if (v == modules[r * n + c + 1] &&
            v == modules[(r + 1) * n + c] &&
            v == modules[(r + 1) * n + c + 1]) {
          penalty += 3;
        }
      }
    }

    // N4: dark module balance deviation from 50%.
    final total = n * n;
    final deviation = (darkCount * 20 - total * 10).abs() ~/ total;
    penalty += deviation * 10;
    return penalty;
  }

  static bool _matchesFinderLike(List<bool> m, int start, int step) {
    final p0 = m[start];
    final p1 = m[start + step];
    final p2 = m[start + step * 2];
    final p3 = m[start + step * 3];
    final p4 = m[start + step * 4];
    final p5 = m[start + step * 5];
    final p6 = m[start + step * 6];
    final p7 = m[start + step * 7];
    final p8 = m[start + step * 8];
    final p9 = m[start + step * 9];
    final p10 = m[start + step * 10];
    final leftPattern =
        p0 && !p1 && p2 && p3 && p4 && !p5 && p6 && !p7 && !p8 && !p9 && !p10;
    final rightPattern =
        !p0 && !p1 && !p2 && !p3 && p4 && !p5 && p6 && p7 && p8 && !p9 && p10;
    return leftPattern || rightPattern;
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is QrMatrix &&
            version == other.version &&
            size == other.size &&
            maskPattern == other.maskPattern &&
            listEquals(_modules, other._modules);
  }

  @override
  int get hashCode =>
      Object.hash(version, size, maskPattern, Object.hashAll(_modules));
}
