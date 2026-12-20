# vodka-zen5

Fork privato di [VODKA](https://github.com/skuza-oss/vodka) (GPL-3.0-or-later), basato su v0.8.1,
per un PC con **Ryzen 7 9800X3D** e **RTX 4060 Ti 8 GB** su Windows.

## Modifiche rispetto a VODKA

- `scripts/build-release.ps1` ha un nuovo parametro `-TargetCpu`. Senza parametro la build resta
  `x86-64-v3` come l'originale. Con `-TargetCpu znver5` il compilatore ottimizza per Zen 5 e usa
  AVX-512. Una build così **non parte** su processori senza AVX-512.
- `tools/zen5-bench/` misura le routine CPU di `larp-formats`: decompressione BCPack e detiling
  delle texture.

Non ancora provato su Windows né in gioco.

## Compilare per il 9800X3D

Requisiti: quelli della sezione "Build from source" del [README](README.md) (Rust, Visual Studio
Build Tools, Windows SDK, DXC, Node.js 24, pnpm 11, NSIS).

```powershell
.\scripts\build-release.ps1 -TargetCpu znver5 -SkipInstaller
```

Il pacchetto portabile finisce in `dist\`.

## Misure (un thread, migliore di 15 ripetizioni)

Misurate in un container Linux con AVX-512, non sul 9800X3D: contano le proporzioni, non i
valori assoluti.

| Routine | x86-64-v3 | znver5 | Differenza |
|---|---:|---:|---:|
| BCPack BC1 | ~228 MB/s | ~247 MB/s | +8% |
| BCPack BC3/BC5 | ~220 MB/s | ~230 MB/s | +4% |
| BCPack BC7 | ~104 MB/s | ~107 MB/s | +3% |
| Detiling | 16-26 GB/s | 18-44 GB/s | variabile, limitato dalla memoria |

Queste routine girano nei thread DirectStorage in background: aiutano il caricamento delle
texture, non gli FPS. Con una 4060 Ti 8 GB gli FPS dipendono dalla GPU; per migliorarli servono
log e numeri dell'overlay F9 presi in gioco.

Per ripetere le misure:

```bash
cd tools/zen5-bench
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo run --release --bin zen5-bench
RUSTFLAGS="-C target-cpu=znver5" cargo run --release --bin zen5-bench
```

## Licenza

Come VODKA: GPL-3.0-or-later. Vedi [LICENSE](LICENSE).
