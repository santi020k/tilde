use std::path::Path;
use std::process::{Command, Output};

fn tilde(directory: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tilde"))
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap()
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn json_ends_with_a_summary_that_counts_the_findings() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "a.md", "We recieve it.\n");
    write(temp.path(), "b.md", "All good.\n");
    let output = tilde(temp.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let lines: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["path"], "a.md");
    assert_eq!(lines[0]["column"], 4);
    // The message leaves out the suggestions, so it stays the same when dictionaries change.
    assert_eq!(lines[0]["message"], "Unknown word `recieve`");
    assert_eq!(
        lines[1],
        serde_json::json!({"type": "summary", "version": 1, "files": 2, "findings": 1})
    );
}

#[test]
fn overlapping_paths_check_a_file_once() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "docs/a.md", "We recieve it.\n");
    let output = tilde(
        temp.path(),
        &[
            "check",
            "--format",
            "json",
            ".",
            "docs",
            "./docs/a.md",
            "docs/a.md",
        ],
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    let summary: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(summary["files"], 1);
    assert_eq!(summary["findings"], 1);
}

#[test]
fn exclusions_apply_to_walked_and_named_files() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "tilde.toml", "[files]\nexclude = [\"gen/\"]\n");
    write(temp.path(), ".gitignore", "ignored.md\n");
    for path in ["gen/a.md", "ignored.md", ".github/a.md"] {
        write(temp.path(), path, "recieve\n");
    }
    assert_eq!(tilde(temp.path(), &["check"]).status.code(), Some(0));
    let named = tilde(temp.path(), &["check", "gen/a.md", ".github/a.md"]);
    assert_eq!(named.status.code(), Some(0));
}

#[test]
fn inclusions_apply_to_walked_and_named_files() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "[files]\ninclude = [\"*.md\", \"/src/\"]\nexclude = [\"gen/\"]\n",
    );
    for path in [
        "docs/a.md",
        "src/deep/b.rs",
        "c.rs",
        "gen/d.md",
        "lib/src/e.rs",
    ] {
        write(temp.path(), path, "recieve\n");
    }
    let output = tilde(temp.path(), &["check"]);
    let text = String::from_utf8(output.stdout).unwrap().replace('\\', "/");
    let paths: Vec<_> = text
        .lines()
        .filter_map(|line| line.split(':').next())
        .collect();
    assert_eq!(paths, ["docs/a.md", "src/deep/b.rs"]);
    let named = tilde(temp.path(), &["check", "c.rs", "gen/d.md", "lib"]);
    assert_eq!(named.status.code(), Some(0));
}

#[test]
fn an_override_ignores_patterns_only_in_its_files() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "[[overrides]]\nfiles = [\"a.json\"]\nignore-patterns = ['\"slug\": \"[a-z-]+\"']\n",
    );
    for path in ["a.json", "b.json"] {
        write(temp.path(), path, "{\"slug\": \"recieve-it\"}\n");
    }
    assert_eq!(
        tilde(temp.path(), &["check", "a.json"]).status.code(),
        Some(0)
    );
    assert_eq!(
        tilde(temp.path(), &["check", "b.json"]).status.code(),
        Some(1)
    );
}

#[test]
fn finds_the_configuration_from_a_subdirectory_and_reads_files_outside_it() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(temp.path(), "tilde.toml", "words = [\"qwxzy\"]\n");
    write(temp.path(), "docs/a.md", "qwxzy\n");
    write(outside.path(), "b.md", "recieve\n");
    assert_eq!(
        tilde(&temp.path().join("docs"), &["check"]).status.code(),
        Some(0)
    );
    let path = outside.path().join("b.md");
    let output = tilde(temp.path(), &["check", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn problems_that_prevent_a_check_exit_with_two() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(
        tilde(temp.path(), &["check", "missing.md"]).status.code(),
        Some(2)
    );
    write(temp.path(), "tilde.toml", "wrods = []\n");
    let output = tilde(temp.path(), &["check"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("wrods"));
}

/// Runs tilde with its own directory for languages and a registry for downloads.
fn tilde_with(directory: &Path, cache: &Path, registry: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tilde"))
        .current_dir(directory)
        .env("TILDE_CACHE_DIR", cache)
        .env("TILDE_NPM_REGISTRY", registry)
        .env("NO_PROXY", "127.0.0.1")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn installed_languages_apply_where_they_are_named() {
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let check = |path: &str| tilde_with(temp.path(), cache.path(), "", &["check", path]);
    write(
        temp.path(),
        "tilde.toml",
        "[[overrides]]\nfiles = [\"es/\"]\nlanguages = [\"es\"]\n",
    );
    write(temp.path(), "es/a.md", "código\n");
    write(temp.path(), "es/b.md", "thorough\n");
    write(temp.path(), "a.md", "código\n");

    let missing = check(".");
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Spanish; run `tilde install`"));

    write(temp.path(), "words.txt", "código\n");
    let store = cache.path().join("languages/2");
    std::fs::create_dir_all(&store).unwrap();
    let output = store.join("es-3.0.10.fst");
    let compiled = tilde(
        temp.path(),
        &[
            "compile-dictionary",
            "--output",
            output.to_str().unwrap(),
            "words.txt",
        ],
    );
    assert!(compiled.status.success());
    assert_eq!(check("es/a.md").status.code(), Some(0));
    assert_eq!(check("es/b.md").status.code(), Some(1));
    assert_eq!(check("a.md").status.code(), Some(1));

    std::fs::write(store.join("es-3.0.10.fst"), "broken").unwrap();
    let broken = check("es/a.md");
    assert_eq!(broken.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&broken.stderr).contains("run `tilde install` to replace it"));
    // Installing again replaces the broken file, which needs the registry.
    let repaired = tilde_with(
        temp.path(),
        cache.path(),
        "http://127.0.0.1:9",
        &["install"],
    );
    assert_eq!(repaired.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&repaired.stderr).contains("could not download"));
}

#[test]
fn words_in_another_script_are_checked_only_in_files_of_a_language_written_in_it() {
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let check = |path: &str| tilde_with(temp.path(), cache.path(), "", &["check", path]);
    write(temp.path(), "words.txt", "привет\nмир\n");
    let store = cache.path().join("languages/2");
    std::fs::create_dir_all(&store).unwrap();
    let output = store.join("ru-2.3.6.fst");
    let compiled = tilde(
        temp.path(),
        &[
            "compile-dictionary",
            "--output",
            output.to_str().unwrap(),
            "words.txt",
        ],
    );
    assert!(compiled.status.success());
    write(
        temp.path(),
        "tilde.toml",
        "[[overrides]]\nfiles = [\"ru/\"]\nlanguages = [\"en\", \"ru\"]\n",
    );
    for path in ["a.md", "ru/a.md"] {
        write(temp.path(), path, "Привет, превет мир, and hello.\n");
    }
    assert_eq!(check("a.md").status.code(), Some(0));
    let checked = check("ru/a.md");
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(checked.stdout).unwrap(),
        "ru/a.md:1:9: unknown word `превет` (did you mean привет?)\n"
    );
}

#[test]
fn a_download_with_the_wrong_checksum_changes_nothing() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let registry = format!("http://{}/", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nwrong")
            .unwrap();
        String::from_utf8(request).unwrap()
    });
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let output = tilde_with(temp.path(), cache.path(), &registry, &["add", "es"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("checksum does not match"));
    assert!(
        server
            .join()
            .unwrap()
            .starts_with("GET /@cspell/dict-es-es/-/dict-es-es-3.0.10.tgz ")
    );
    assert!(!temp.path().join("tilde.toml").exists());
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn adding_a_language_keeps_the_rest_of_the_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    write(temp.path(), "tilde.toml", "# Ours\nwords = [\"qwxzy\"]\n");
    let output = tilde_with(temp.path(), cache.path(), "", &["add", "en-gb"]);
    assert!(output.status.success());
    let text = std::fs::read_to_string(temp.path().join("tilde.toml")).unwrap();
    assert!(text.starts_with("# Ours\nwords = [\"qwxzy\"]\n"));
    assert!(text.contains("languages = [\"en\", \"en-gb\"]"));
    // Nothing is left beside it.
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[test]
#[ignore = "downloads every language from the npm registry"]
fn installs_every_language() {
    let temp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| tilde_with(temp.path(), cache.path(), "", args);
    // tilde: disable
    for (language, text) in [
        ("ca", "Aquesta col·lecció d'imatges és intel·ligent."),
        (
            "es",
            "El usuario añade un idioma y comprueba la configuración.",
        ),
        (
            "fr",
            "Lorsqu'un utilisateur télécharge l'outil, jusqu'à aujourd'hui.",
        ),
        ("it", "Dell'acqua, quest'anno, perché la città è più bella."),
        ("pt", "O utilizador descarrega o dicionário e as ações."),
        ("pt-br", "O usuário baixa o dicionário e as ações."),
        (
            "cs",
            "Uživatel přidá jazyk a zkontroluje nastavení programu.",
        ),
        (
            "da",
            "Brugeren tilføjer et sprog og kontrollerer sprogindstillingerne.",
        ),
        (
            "de",
            "Der Benutzer fügt eine Sprache hinzu und überprüft die Spracheinstellungen.",
        ),
        (
            "de-at",
            "Im Jänner kauft der Benutzer Topfen, Kren und Karfiol.",
        ),
        ("eo", "La uzanto aldonas lingvon kaj kontrolas la agordojn."),
        ("fi", "Käyttäjä lisää kielen ja tarkistaa asetukset."),
        (
            "gl",
            "O usuario engade unha lingua e comproba a configuración.",
        ),
        ("hr", "Korisnik dodaje jezik i provjerava postavke."),
        (
            "id",
            "Pengguna menambahkan bahasa dan memeriksa pengaturan.",
        ),
        ("lv", "Lietotājs pievieno valodu un pārbauda iestatījumus."),
        (
            "nb",
            "Brukeren legger til et språk og kontrollerer språkinnstillingene.",
        ),
        (
            "nl",
            "De gebruiker voegt een taal toe en controleert de taalinstellingen.",
        ),
        ("pl", "Użytkownik dodaje język i sprawdza ustawienia."),
        ("ro", "Utilizatorul adaugă o limbă și verifică setările."),
        ("sk", "Používateľ pridá jazyk a skontroluje nastavenia."),
        ("sl", "Uporabnik doda jezik in preveri nastavitve."),
        ("sr-latn", "Korisnik dodaje jezik i proverava podešavanja."),
        (
            "sv",
            "Användaren lägger till ett språk och kontrollerar språkinställningarna.",
        ),
        ("tr", "Kullanıcı bir dil ekler ve IŞIK ayarlarını İnceler."),
        (
            "en-au",
            "The organisation analysed the colour of the harbour.",
        ),
        (
            "en-ca",
            "The organization's colour centre analyzes the neighbour's harbour.",
        ),
        (
            "fr-90",
            "Le maitre connait le cout de l'évènement, et il parait que l'ognon est bon.",
        ),
        ("lt", "Naudotojas prideda kalbą ir patikrina nustatymus."),
        (
            "nn",
            "Brukaren legg til eit språk og kontrollerer innstillingane.",
        ),
        ("bg", "Потребителят добавя език и проверява настройките."),
        (
            "el",
            "Ο χρήστης προσθέτει μια γλώσσα και ελέγχει τις ΡΥΘΜΙΣΕΙΣ.",
        ),
        ("mk", "Корисникот додава јазик и ги проверува подесувањата."),
        (
            "ru",
            "Пользователь добавляет язык и ещё раз проверяет настройки.",
        ),
        ("sr-cyrl", "Корисник додаје језик и проверава подешавања."),
        (
            "uk",
            "Користувач додає мову та пʼять разів перевіряє налаштування.",
        ),
    ] {
        // tilde: enable
        write(temp.path(), "tilde.toml", "languages = []\n");
        let added = run(&["add", language]);
        assert!(added.status.success(), "{added:?}");
        write(temp.path(), "a.txt", text);
        let checked = run(&["check"]);
        assert!(checked.status.success(), "{language}: {checked:?}");
    }
    // Passing would prove nothing if the words of another script were skipped.
    for (language, typo) in [
        ("bg", "Потребителт"),
        ("el", "γλώσα"),
        ("mk", "Корисникк"),
        ("ru", "Пользоватль"),
        ("sr-cyrl", "Корисникк"),
        ("uk", "Користувачь"),
    ] {
        write(
            temp.path(),
            "tilde.toml",
            &format!("languages = [\"{language}\"]\n"),
        );
        write(temp.path(), "a.txt", typo);
        let checked = run(&["check"]);
        assert_eq!(checked.status.code(), Some(1), "{language}: {checked:?}");
    }
}

#[test]
fn ignore_adds_words_to_the_nearest_configuration() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "# Team words\nwords = [\"alpha\"]\n",
    );
    write(temp.path(), "docs/a.md", "Qwxzy and zzqx.\n");
    let docs = temp.path().join("docs");
    assert_eq!(tilde(&docs, &["check"]).status.code(), Some(1));
    let words = tilde(&docs, &["words", "--plain"]);
    assert_eq!(String::from_utf8(words.stdout).unwrap(), "qwxzy\nzzqx\n");

    let output = tilde(&docs, &["ignore", "Qwxzy", "zzqx", "alpha"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(temp.path().join("tilde.toml")).unwrap(),
        "# Team words\nwords = [\"alpha\", \"Qwxzy\", \"zzqx\"]\n"
    );
    assert_eq!(tilde(&docs, &["check"]).status.code(), Some(0));

    let again = tilde(&docs, &["ignore", "QWXZY"]);
    assert!(
        String::from_utf8(again.stderr)
            .unwrap()
            .contains("already accepts")
    );
}

#[test]
fn ignore_starts_a_configuration_where_there_is_none() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "a.md", "Qwxzy\n");
    assert_eq!(
        tilde(temp.path(), &["ignore", "qwxzy"]).status.code(),
        Some(0)
    );
    assert_eq!(
        std::fs::read_to_string(temp.path().join("tilde.toml")).unwrap(),
        "words = [\"qwxzy\"]\n"
    );
    assert_eq!(tilde(temp.path(), &["check"]).status.code(), Some(0));
}

#[test]
fn forbidden_words_name_their_rule_and_replacements() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "flag-words = [\"whitelist->allowlist\"]\n",
    );
    write(temp.path(), "a.md", "Use the whitelist.\n");
    let output = tilde(temp.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let finding: serde_json::Value = serde_json::from_str(
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(finding["rule"], "forbidden-word");
    assert_eq!(finding["word"], "whitelist");
    assert_eq!(finding["message"], "Forbidden word `whitelist`");
    assert_eq!(finding["suggestions"], serde_json::json!(["allowlist"]));

    let human = tilde(temp.path(), &["check"]);
    assert_eq!(
        String::from_utf8(human.stdout).unwrap(),
        "a.md:1:9: forbidden word `whitelist` (did you mean allowlist?)\n"
    );
    let github = tilde(temp.path(), &["check", "--format", "github"]);
    assert_eq!(
        String::from_utf8(github.stdout).unwrap(),
        "::warning file=a.md,line=1,col=9,title=forbidden-word::Forbidden word `whitelist`; did you mean allowlist?\n"
    );
    let words = tilde(temp.path(), &["words"]);
    assert_eq!(String::from_utf8(words.stdout).unwrap(), "");
}

#[test]
fn naming_the_configuration_or_a_word_list_checks_every_file() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "[[dictionaries]]\nname = \"team\"\npath = \"words/team.txt\"\n",
    );
    write(temp.path(), "words/team.txt", "qwxzy\n");
    write(temp.path(), "a.md", "We met Qwxzy.\n");
    write(temp.path(), "b.md", "We recieve it.\n");
    let findings = |args: &[&str]| {
        let mut args = args.to_vec();
        args.splice(0..0, ["check", "--format", "json"]);
        let output = tilde(temp.path(), &args);
        let stdout = String::from_utf8(output.stdout).unwrap();
        let summary: serde_json::Value =
            serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
        summary["findings"].as_u64().unwrap()
    };
    assert_eq!(findings(&["a.md"]), 0);

    // A word taken out of a list may now be unknown in any file, not only in the list.
    write(temp.path(), "words/team.txt", "other\n");
    assert_eq!(findings(&["a.md"]), 1);
    assert_eq!(findings(&["./words/team.txt"]), 2);
    assert_eq!(findings(&["tilde.toml"]), 2);

    let human = tilde(temp.path(), &["check", "words/../tilde.toml"]);
    assert!(
        String::from_utf8(human.stderr)
            .unwrap()
            .contains("note: words/../tilde.toml applies to every file")
    );
}

#[test]
fn a_dictionary_of_the_project_may_take_the_name_of_a_built_in_one() {
    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "tilde.toml",
        "[[dictionaries]]\nname = \"sql\"\npath = \"sql.txt\"\nenabled = false\n\n[[overrides]]\nfiles = [\"docs/\"]\nuse-dictionaries = [\"sql\"]\n",
    );
    write(temp.path(), "sql.txt", "qwxzy\n");
    // The name means the project's dictionary, and `.sql` files still get the built-in one.
    write(temp.path(), "docs/a.md", "Qwxzy\n");
    write(temp.path(), "b.md", "Qwxzy\n");
    write(temp.path(), "c.sql", "nvarchar\n");
    let output = tilde(temp.path(), &["words", "--plain"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "qwxzy\n");

    // An import keeps the name that cspell gave the dictionary, and the result runs.
    let imported = tempfile::tempdir().unwrap();
    write(
        imported.path(),
        "cspell.json",
        r#"{"dictionaryDefinitions": [{"name": "php", "path": "./words.txt"}], "dictionaries": ["php"]}"#,
    );
    write(imported.path(), "words.txt", "qwxzy\n");
    write(imported.path(), "a.php", "<?php // qwxzy nvarchar\n");
    assert_eq!(
        tilde(imported.path(), &["import", "cspell.json"])
            .status
            .code(),
        Some(0)
    );
    let output = tilde(imported.path(), &["words", "--plain"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "nvarchar\n");
}

/// What a JSON report found, as path and word, and how many files it checked.
fn found(output: &Output) -> (Vec<(String, String)>, u64) {
    let mut findings = Vec::new();
    let mut files = 0;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        match record["type"].as_str() {
            Some("finding") => findings.push((
                record["path"].as_str().unwrap().to_owned(),
                record["word"].as_str().unwrap().to_owned(),
            )),
            _ => files = record["files"].as_u64().unwrap(),
        }
    }
    (findings, files)
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(path, word)| ((*path).to_owned(), (*word).to_owned()))
        .collect()
}

fn check_cached(directory: &Path, cache: &Path, paths: &[&str]) -> Output {
    let mut args = vec![
        "check",
        "--format",
        "json",
        "--cache-location",
        cache.to_str().unwrap(),
    ];
    args.extend(paths);
    tilde(directory, &args)
}

fn stored(cache: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(cache).unwrap()).unwrap()
}

/// Plants a finding in the cache that no check would find, to tell a reused result from a new one.
fn plant(cache: &Path, key: &str, hash: Option<&str>) {
    let mut stored = stored(cache);
    let entry = &mut stored["files"][key];
    entry["findings"] = serde_json::json!([[1, 1, "planted", "unknown-word"]]);
    if let Some(hash) = hash {
        entry["hash"] = hash.into();
    }
    std::fs::write(cache, serde_json::to_vec(&stored).unwrap()).unwrap();
}

#[test]
fn the_cache_reuses_results_until_a_file_or_the_configuration_changes() {
    let temp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let cache = elsewhere.path().join("results.json");
    write(temp.path(), "a.md", "We recieve it.\n");
    write(temp.path(), "b.md", "All good.\n");
    let first = check_cached(temp.path(), &cache, &[]);
    assert_eq!(first.status.code(), Some(1));
    assert_eq!(found(&first), (pairs(&[("a.md", "recieve")]), 2));

    // The text of b.md has not changed, so its stored result comes back.
    plant(&cache, "b.md", None);
    let output = check_cached(temp.path(), &cache, &[]);
    let expected = pairs(&[("a.md", "recieve"), ("b.md", "planted")]);
    assert_eq!(found(&output), (expected, 2));

    // An edit is seen right after a run, even one that keeps the size.
    write(temp.path(), "b.md", "All zzqx.\n");
    let output = check_cached(temp.path(), &cache, &[]);
    let expected = pairs(&[("a.md", "recieve"), ("b.md", "zzqx")]);
    assert_eq!(found(&output), (expected, 2));

    // A new configuration starts over.
    write(temp.path(), "tilde.toml", "words = [\"recieve\"]\n");
    let output = check_cached(temp.path(), &cache, &[]);
    assert_eq!(found(&output), (pairs(&[("b.md", "zzqx")]), 2));
    let words = tilde(
        temp.path(),
        &[
            "words",
            "--plain",
            "--cache-location",
            cache.to_str().unwrap(),
        ],
    );
    assert_eq!(String::from_utf8(words.stdout).unwrap(), "zzqx\n");
}

#[test]
fn the_cache_does_not_read_a_file_whose_size_and_times_are_unchanged() {
    let temp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let cache = elsewhere.path().join("results.json");
    write(temp.path(), "a.md", "All good.\n");
    write(temp.path(), "b.bin", "zz\0recieve\n");
    // The times of a file that changed within the last two seconds are not trusted.
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert_eq!(found(&check_cached(temp.path(), &cache, &[])).1, 1);
    let entry = &stored(&cache)["files"]["a.md"];
    assert!(entry["stamp"].is_string());

    // With a hash that no text has, only an entry found by its stamp can answer.
    plant(&cache, "a.md", Some("0"));
    let output = check_cached(temp.path(), &cache, &[]);
    assert_eq!(found(&output), (pairs(&[("a.md", "planted")]), 1));

    write(temp.path(), "a.md", "All zzqx.\n");
    let output = check_cached(temp.path(), &cache, &[]);
    assert_eq!(found(&output), (pairs(&[("a.md", "zzqx")]), 1));
}

#[test]
fn a_damaged_cache_is_rebuilt() {
    let temp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let cache = elsewhere.path().join("results.json");
    write(temp.path(), "a.md", "We recieve it.\n");
    std::fs::write(&cache, "{\"format\": ").unwrap();
    let output = check_cached(temp.path(), &cache, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(found(&output), (pairs(&[("a.md", "recieve")]), 1));
    assert!(stored(&cache)["files"]["a.md"]["hash"].is_string());
}

#[test]
fn a_cache_among_the_files_is_not_checked() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "a.md", "We recieve it.\n");
    let cache = Path::new("results.json");
    for _ in 0..2 {
        let output = check_cached(temp.path(), cache, &[]);
        assert_eq!(found(&output), (pairs(&[("a.md", "recieve")]), 1));
    }
    let named = check_cached(temp.path(), cache, &["results.json", "a.md"]);
    assert_eq!(found(&named), (pairs(&[("a.md", "recieve")]), 1));
}

#[test]
fn the_cache_keeps_files_a_run_did_not_reach_and_forgets_deleted_ones() {
    let temp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let cache = elsewhere.path().join("results.json");
    write(temp.path(), "a.md", "We recieve it.\n");
    write(temp.path(), "b.md", "All good.\n");
    check_cached(temp.path(), &cache, &[]);
    write(temp.path(), "a.md", "We receive it.\n");
    check_cached(temp.path(), &cache, &["a.md"]);
    let files = stored(&cache)["files"].clone();
    assert!(files["a.md"]["findings"].is_null());
    assert!(files["b.md"].is_object());

    std::fs::remove_file(temp.path().join("b.md")).unwrap();
    check_cached(temp.path(), &cache, &[]);
    assert!(stored(&cache)["files"]["b.md"].is_null());
}

#[test]
fn the_cache_lives_in_the_directory_for_languages() {
    let temp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write(temp.path(), "a.md", "We recieve it.\n");
    let run = |home: Option<&Path>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tilde"));
        command.current_dir(temp.path()).args(["check", "--cache"]);
        for name in ["TILDE_CACHE_DIR", "XDG_CACHE_HOME", "HOME", "LOCALAPPDATA"] {
            command.env_remove(name);
        }
        if let Some(home) = home {
            command.env("TILDE_CACHE_DIR", home);
        }
        command.output().unwrap()
    };
    assert_eq!(run(Some(home.path())).status.code(), Some(1));
    let saved: Vec<_> = std::fs::read_dir(home.path().join("checks"))
        .unwrap()
        .collect();
    assert_eq!(saved.len(), 1);

    // Without a directory for it, the check runs as it would without the cache.
    let output = run(None);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("note: running without the cache"));
}
