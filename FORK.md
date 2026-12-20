# vodka-zen5

Fork privato di [VODKA](https://github.com/skuza-oss/vodka) (GPL-3.0-or-later), basato su v0.8.1,
per un PC con **Ryzen 7 9800X3D** e **RTX 4060 Ti 8 GB** su Windows.

## Modifiche rispetto a VODKA

- `scripts/build-release.ps1` ha un nuovo parametro `-TargetCpu`, che in questo fork vale
  **`znver5`** di default: il compilatore ottimizza per Zen 5 e usa AVX-512. Una build così **non
  parte** su processori senza AVX-512. Per quelli serve `-TargetCpu x86-64-v3`, come l'originale.
- **Impostazioni grafiche da PengVIn.** Sette controlli di qualità del gioco che VODKA non aveva:
  illuminazione ambientale, capelli, illuminazione delle particelle, diffusione del cielo, terreno,
  ombre del terreno e dettaglio volumetrico. Offset, tipi e valori di riferimento vengono dalla
  tabella verificata di PengVIn (`crates/pengvin-loader/src/graphics_settings.rs`) per la
  versione 1.0.2.1 del gioco. Si trovano tra le impostazioni sperimentali (launcher: **Engine
  overrides**, file: sezione `[untested]`, F10) e valgono dal **prossimo avvio**. Ogni voce dice
  cosa usano Series S e Series X. Anche la descrizione di **Texture quality** ora riporta i valori
  misurati da PengVIn.
- **Watchdog del gioco (da PengVIn), attivo di default.** Il gioco si chiude da solo se non produce un
  frame per 30 secondi o se il suo "battito" è fermo da 300 secondi. Questo fork
  disattiva queste chiusure, così un blocco lungo (compilazione di shader, GPU sotto
  sforzo) non termina la partita. Le 4 patch vengono applicate solo se i byte del gioco sono
  esattamente quelli attesi, altrimenti nessuna. Per tornare al comportamento originale,
  in PowerShell prima di aprire il launcher: `$env:LARP_HOLD_WATCHDOG = '0'` (o in modo permanente
  `setx LARP_HOLD_WATCHDOG 0`). VODKA già "nutre" il watchdog mentre compila le pipeline, quindi
  questa opzione serve per gli altri blocchi. Lo svantaggio: se il gioco si blocca davvero, non si
  chiude più da solo e va chiuso a mano.
- **Overflow dell'heap delle costanti (da PengVIn), sperimentale, attivo di default.** Gli shader del gioco
  prendono le costanti da un heap di 18 MiB. Quando è pieno, il gioco restituisce un blocco non
  valido senza controllarlo: con la telecamera lontana e lo zoom stretto (mirini, modalità foto)
  questo porta a blocchi di secondi, crash o perdita del dispositivo grafico. Con il fix le
  richieste che non ci stanno vengono servite da una riserva
  aggiunta in coda alle regioni grafiche del gioco, mappata 4 MiB alla volta con le stesse chiamate
  che usa il gioco. In PengVIn la riserva è di 256 MiB. Qui è di **32 MiB**, perché VODKA tiene
  tutto l'heap grafico in VRAM: costa circa 32 MiB di memoria video invece di 256. Se anche la
  riserva si esaurisce, il gioco si chiude con un errore nel log invece di bloccarsi. Si spegne
  con `LARP_CONSTANT_HEAP_OVERFLOW=0`. Nel log cerca `constant heap`.
- **Esposizione col telefono (da PengVIn), attivo di default.** Quando tiri fuori o metti via il
  telefono, il gioco azzera per 3 frame la media dell'esposizione automatica, e la scena fa uno
  scatto di circa mezzo stop più chiara o più scura. Il fix rimette il contatore com'era solo per il
  modificatore del telefono: la sfocatura dietro il telefono resta, e i tagli di telecamera si
  comportano come prima. Prima di agganciarsi controlla il codice delle quattro funzioni coinvolte.
  Si spegne con `LARP_PHONE_EXPOSURE=0`. Nel log cerca `phone exposure`.
- `tools/zen5-bench/` misura le routine CPU di `larp-formats`: decompressione BCPack e detiling
  delle texture.

Niente di tutto questo è ancora provato in gioco. Il codice Rust per Windows passa il controllo dei
tipi e clippy (con compilatori C e DXC finti), e i test sulle parti indipendenti dal sistema passano.

## Compilare per il 9800X3D

Requisiti: quelli della sezione "Build from source" del [README](README.md) (Rust, Visual Studio
Build Tools, Windows SDK, DXC, Node.js 24, pnpm 11, NSIS).

```powershell
.\scripts\build-release.ps1 -SkipInstaller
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

## Punto di partenza per 8 GB di VRAM (da provare)

Valori di Series S, presi da PengVIn, per le voci che pesano di più sulla memoria video. Vanno nella
sezione `[untested]` del `settings.ini` di VODKA (oppure in **Engine overrides** nel launcher), con il
profilo console Series X. Non sono provati: se la VRAM nell'overlay F9 resta sotto i 7 GB, riporta
una voce alla volta al valore di Series X.

```ini
[untested]
texture_quality = medium
hair_quality = medium
particle_lighting_quality = low
terrain_quality = low
volumetrics_lighting_quality = low
vehicle_hd_count = 0
```

## Licenza

Come VODKA: GPL-3.0-or-later. Vedi [LICENSE](LICENSE). Le informazioni sulle impostazioni grafiche
vengono da [PengVIn](https://radicle.network/nodes/iris.radicle.network/rad%3Az2K8fticzSEZb5PF9YDFk2GHY3V3b) (GPL-3.0-or-later).
