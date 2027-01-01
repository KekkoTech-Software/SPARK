```
███████╗██████╗  █████╗ ██████╗ ██╗  ██╗
██╔════╝██╔══██╗██╔══██╗██╔══██╗██║ ██╔╝
███████╗██████╔╝███████║██████╔╝█████╔╝
╚════██║██╔═══╝ ██╔══██║██╔══██╗██╔═██╗
███████║██║     ██║  ██║██║  ██║██║  ██╗
╚══════╝╚═╝     ╚═╝  ╚═╝╚═╝  ╚═╝╚═╝  ╚═╝

  Software Packages And Releases Keeper
          Copyright © KekkoTech
```

One command that installs and updates the KekkoTech programs.
Un solo comando che installa e aggiorna i programmi KekkoTech.

[kekko.tech/spark](https://kekko.tech/spark)

[![ci](https://github.com/KekkoTech-Software/SPARK/actions/workflows/ci.yml/badge.svg)](https://github.com/KekkoTech-Software/SPARK/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/KekkoTech-Software/SPARK?color=orange)](https://github.com/KekkoTech-Software/SPARK/releases/latest)

**[English](#english) · [Italiano](#italiano)**

---

## English

### Install

**macOS and Linux**

```sh
curl -fsSL https://downloads.kekkotech.com/spark/install.sh | sh
```

**Windows 10 and 11**, from PowerShell or from the Command Prompt

```powershell
powershell -c "curl.exe -fsSL https://downloads.kekkotech.com/spark/install.ps1 | Out-String | iex"
```

Then open a new terminal and run `spark`.

**Install SPARK + SPARK GUI together**

**macOS and Linux**

```sh
curl -fsSL https://downloads.kekkotech.com/spark/install-gui.sh | sh
```

**Windows 10 and 11**

```powershell
powershell -c "curl.exe -fsSL https://downloads.kekkotech.com/spark/install-gui.ps1 | Out-String | iex"
```

If you already have SPARK installed, run `spark install spark-gui`.

### Use

```
$ spark

  ╭───────────────────┬───────────────┬───────────────┬────────────────────╮
  │ PRODUCT           │ INSTALLED     │ LATEST        │ STATUS             │
  ├───────────────────┼───────────────┼───────────────┼────────────────────┤
  │ spiker-scoresheet │ 2027.1.0-rc.1 │ 2027.1.0-rc.1 │ ● up to date       │
  │ spiker-scoreboard │ 2026.2.1      │ 2026.2.2      │ ▲ update available │
  │ blueprint         │ -             │ 2026.2.1      │ ○ not installed    │
  │ arianna           │ 0.1.0         │ 0.1.0         │ ● up to date       │
  │ spark             │ 0.1.0         │ 0.1.0         │ ● up to date       │
  ╰───────────────────┴───────────────┴───────────────┴────────────────────╯
```

| Command | What it does |
|---|---|
| `spark` | what is installed, what can be updated (`spark status` does the same) |
| `spark gui` | opens SPARK GUI |
| `spark open blueprint` | opens an installed desktop application |
| `spark install blueprint` | installs the latest version for your system |
| `spark install blueprint@2026.2.0` | installs that version, older ones too |
| `spark install --all` | installs all available products |
| `spark update --all` | updates everything that is installed, SPARK included. `spark update` does the same |
| `spark update --all --beta` | the same, test versions included |
| `spark update arianna spark` | updates only these |
| `spark versions blueprint` | lists the published versions |
| `spark settings` | shows the settings |
| `spark settings --autorun-true` | runs SPARK in the background at login and every 30 minutes, `--autorun-false` stops it |
| `spark settings blueprint --autoupdate` | updates it automatically, with `--beta` to test versions too. `--autoupdate-false` turns it off |
| `spark settings --all --autoupdate` | enables automatic updates for all products (`--autoupdate-false` turns them off) |
| `spark log` | prints the background update log |
| `spark uninstall blueprint` | removes it, your data and settings stay |
| `spark uninstall --all` | removes all installed products (keeps SPARK) |
| `spark uninstall` | removes SPARK itself, the products stay |

`--beta` also considers test versions. Those who already have one keep receiving
them, as in the applications themselves.

### Products

| Name | Program | Where it goes |
|---|---|---|
| `spiker-scoresheet` | Spiker Scoresheet | see below |
| `spiker-scoreboard` | Spiker Scoreboard | see below |
| `blueprint` | Blueprint | see below |
| `spark-gui` | [SPARK GUI](https://github.com/KekkoTech-Software/SPARK-GUI) | see below |
| `arianna` | [Arianna](https://github.com/KekkoTech-Software/arianna) | cargo, it takes [Rust](https://rustup.rs) |
| `spark` | SPARK | replaces itself |

| System | Package | Folder |
|---|---|---|
| macOS, Apple Silicon and Intel | universal app | `/Applications`, or `~/Applications` without permission |
| Windows x64 | installer, silent | the one of the installer |
| Debian, Ubuntu and derived, x64 and arm64 | `.deb`, through `apt` | `/opt` |
| Other Linux, x64 and arm64 | `.tar.gz` | `~/.local/share/spark` |

### Good to know

- Every download is checked against the SHA-256 published by GitHub. Without a
  checksum, or with a different one, nothing is installed.
- An open application is never touched: close it and try again.
- On macOS, and on Linux without `.deb`, the old version comes back if the new
  one cannot take its place.
- In the background SPARK updates only the products with `--autoupdate`, at login and
  every 30 minutes. Transient download errors are retried automatically, and an open
  application or offline computer is tried again on the next check. On Debian and Ubuntu
  the applications take the administrator password, so in the background they are
  skipped. On Linux it takes a desktop. `spark settings` says where the log is.
- Colors turn off with `NO_COLOR=1`, and by themselves in a pipe.
- Add `--json` to `spark`, `spark list`, `spark versions PRODUCT`, or `spark settings` for machine-readable JSON output.
- SPARK remembers the published versions for 5 minutes, because GitHub allows 60
  requests an hour for each network. `--refresh` asks again. `GITHUB_TOKEN`, if set,
  raises the limit.

### Development

```sh
cargo test
cargo run -- list
```

To publish a version, change it in `Cargo.toml` and push the tag `vX.Y.Z`: GitHub
Actions tests it on the three systems, builds it and publishes it.

### Add a product

**1.** Add a line to [`products.json`](products.json):

```json
{ "id": "my-app", "name": "My App", "type": "app", "source": "My-App-Releases" }
```

| Field | What it is |
|---|---|
| `id` | what people type: `spark install my-app`. Lowercase, digits and `-` |
| `name` | the name of the application, the same as `productName` |
| `type` | `app` for an Electron application, `crate` for a Rust command |
| `source` | the repository with the releases, or the name on crates.io |

**2.** Check it: every package has to be in the latest release.

```sh
cargo run -- check
```

**3.** Push to `main`. That is all: SPARK reads the published `products.json`, so the
product appears to everyone, without a new version of SPARK.

An `app` publishes the releases with the tag `vX.Y.Z` and these files, the ones
electron-builder makes with the configuration of Blueprint:

| System | File, for `my-app` 1.2.3 |
|---|---|
| macOS | `My-App-1.2.3-mac.zip` |
| Windows | `KTS.My.App.Setup.exe` |
| Debian, Ubuntu | `kts-my-app_1.2.3_amd64.deb`, `kts-my-app_1.2.3_arm64.deb` |
| Other Linux | `kts-my-app-1.2.3.tar.gz`, `kts-my-app-1.2.3-arm64.tar.gz` |

---

## Italiano

### Installazione

**macOS e Linux**

```sh
curl -fsSL https://downloads.kekkotech.com/spark/install.sh | sh
```

**Windows 10 e 11**, da PowerShell o dal Prompt dei comandi

```powershell
powershell -c "curl.exe -fsSL https://downloads.kekkotech.com/spark/install.ps1 | Out-String | iex"
```

Poi apri un nuovo terminale e scrivi `spark`.

**Installare insieme SPARK + SPARK GUI**

**macOS e Linux**

```sh
curl -fsSL https://downloads.kekkotech.com/spark/install-gui.sh | sh
```

**Windows 10 e 11**

```powershell
powershell -c "curl.exe -fsSL https://downloads.kekkotech.com/spark/install-gui.ps1 | Out-String | iex"
```

Se hai già installato SPARK, basta `spark install spark-gui`.

### Uso

| Comando | Cosa fa |
|---|---|
| `spark` | cosa è installato, cosa si può aggiornare (anche `spark status`) |
| `spark gui` | apre SPARK GUI |
| `spark open blueprint` | apre un'applicazione desktop installata |
| `spark install blueprint` | installa l'ultima versione adatta al tuo sistema |
| `spark install blueprint@2026.2.0` | installa quella versione, anche più vecchia |
| `spark install --all` | installa tutti i prodotti disponibili |
| `spark update --all` | aggiorna tutto quello che è installato, SPARK compreso. `spark update` fa lo stesso |
| `spark update --all --beta` | lo stesso, comprese le versioni di prova |
| `spark update arianna spark` | aggiorna solo questi |
| `spark versions blueprint` | elenca le versioni pubblicate |
| `spark settings` | mostra le impostazioni |
| `spark settings --autorun-true` | avvia SPARK in background all'accesso e ogni 30 minuti, con `--autorun-false` smette |
| `spark settings blueprint --autoupdate` | lo aggiorna in automatico, con `--beta` anche alle versioni di prova. `--autoupdate-false` lo disattiva |
| `spark settings --all --autoupdate` | attiva gli aggiornamenti automatici per tutti i prodotti (`--autoupdate-false` li disattiva) |
| `spark log` | mostra il registro degli aggiornamenti in background |
| `spark uninstall blueprint` | lo toglie, i tuoi dati e le impostazioni restano |
| `spark uninstall --all` | toglie tutti i prodotti installati (lascia SPARK) |
| `spark uninstall` | toglie SPARK stesso, i prodotti restano |

Con `--beta` si considerano anche le versioni di prova. Chi ne ha già una continua a
riceverle, come nelle applicazioni.

I prodotti sono `spiker-scoresheet`, `spiker-scoreboard`, `blueprint`, `spark-gui`, `arianna` (che
richiede [Rust](https://rustup.rs)) e `spark`.

### Da sapere

- Ogni download è confrontato con l'impronta SHA-256 pubblicata da GitHub. Se manca,
  o è diversa, non si installa niente.
- Un'applicazione aperta non viene mai toccata: chiudila e riprova.
- Su macOS, e su Linux senza `.deb`, se la versione nuova non riesce a prendere il
  suo posto torna quella di prima.
- Su Debian e Ubuntu serve la password di amministratore, perché installa `apt`.
- SPARK ricorda per 5 minuti le versioni pubblicate, perché GitHub accetta 60 richieste
  l'ora per rete. Con `--refresh` ricontrolla subito.
- In background SPARK aggiorna solo i prodotti con `--autoupdate`, all'accesso e ogni
  30 minuti. I download interrotti vengono ritentati in automatico, e un'applicazione
  aperta o l'assenza di rete vengono ricontrollati al giro successivo. Su Debian e
  Ubuntu le applicazioni richiedono la password di amministratore, quindi in background
  vengono saltate. Su Linux serve un ambiente desktop. `spark settings` dice dov'è il
  registro.
- I colori si spengono con `NO_COLOR=1`, e da soli quando l'uscita va in un file.
- Aggiungi `--json` a `spark`, `spark list`, `spark versions PRODUCT` o `spark settings` per un output JSON leggibile da programmi esterni.

### Aggiungere un prodotto

1. Aggiungi una riga a [`products.json`](products.json):

   ```json
   { "id": "my-app", "name": "My App", "type": "app", "source": "My-App-Releases" }
   ```

   `id` è il nome da scrivere nei comandi, `name` è il `productName` dell'applicazione,
   `type` è `app` (Electron) o `crate` (comando Rust), `source` è il repository delle
   release oppure il nome su crates.io.
2. Controlla che nell'ultima release ci siano i pacchetti di tutti i sistemi, con i
   [nomi giusti](#add-a-product): `cargo run -- check`
3. Fai push su `main`. Il prodotto compare a tutti, senza una nuova versione di SPARK.

---

## License

[GPL-2.0-only](LICENSE). Copyright &copy; 2027 KekkoTech Software.
