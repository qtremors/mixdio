// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Writes the licenses of everything that is built into the app, for the packages.
//!
//! `cargo run -p mixdio-core --example notices -- <target> <file>`

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

const MIT: &str = "\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the \"Software\"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
";
const RULE: &str =
    "\n================================================================================\n";

struct Package {
    name: String,
    version: String,
    license: String,
    authors: String,
    address: String,
    folder: PathBuf,
}

impl Package {
    fn read(package: &Value) -> Result<Self> {
        let text = |key: &str| package[key].as_str().unwrap_or_default().to_owned();
        let authors = package["authors"].as_array().into_iter().flatten();
        let authors: Vec<_> = authors.filter_map(Value::as_str).collect();
        let manifest = PathBuf::from(text("manifest_path"));
        Ok(Self {
            name: text("name"),
            version: text("version"),
            license: text("license"),
            authors: authors.join(", "),
            address: text("repository"),
            folder: manifest.parent().context("No folder")?.to_path_buf(),
        })
    }

    fn may_be_mit(&self) -> bool {
        self.license
            .split(" OR ")
            .flat_map(|part| part.split('/'))
            .any(|part| part.trim() == "MIT")
    }

    /// The license texts that came with it. Where there is a choice, the short one is enough.
    fn texts(&self) -> Result<Vec<String>> {
        let mut files = Vec::new();
        for file in std::fs::read_dir(&self.folder)? {
            let file = file?;
            let name = file.file_name().to_string_lossy().to_ascii_lowercase();
            let known = [
                "license",
                "licence",
                "copying",
                "copyright",
                "notice",
                "unlicense",
            ];
            if file.file_type()?.is_file() && known.iter().any(|start| name.starts_with(start)) {
                files.push((name, file.path()));
            }
        }
        files.sort();
        if self.may_be_mit() && files.iter().any(|(name, _)| name.contains("mit")) {
            files.retain(|(name, _)| name.contains("mit") || name.starts_with("notice"));
        }
        let texts = files.iter().map(|(_, file)| read_text(file));
        let mut texts = texts.collect::<Result<Vec<_>>>()?;
        if texts.is_empty() {
            let mut text = format!("Copyright (c) {}\n", self.holders());
            if self.may_be_mit() {
                write!(text, "\nMIT License\n\n{MIT}")?;
            } else {
                writeln!(text, "Licensed under {}. See its source.", self.license)?;
            }
            texts.push(text);
        }
        Ok(texts)
    }

    fn holders(&self) -> String {
        if self.authors.is_empty() {
            format!("the authors of {}", self.name)
        } else {
            self.authors.clone()
        }
    }
}

fn read_text(file: &Path) -> Result<String> {
    let bytes = std::fs::read(file).with_context(|| format!("Cannot read {}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    Ok(text.trim_start_matches('\u{feff}').trim_end().to_owned() + "\n")
}

/// What is linked into the app itself. Tools that only run while it is built are left out, except
/// for macros, whose output becomes part of it.
fn included(metadata: &Value) -> Result<HashSet<String>> {
    let nodes = metadata["resolve"]["nodes"]
        .as_array()
        .context("No dependencies")?;
    let nodes: HashMap<_, _> = nodes
        .iter()
        .map(|node| (node["id"].as_str(), node))
        .collect();
    let packages = metadata["packages"].as_array().context("No packages")?;
    let app = packages.iter().find(|package| package["name"] == "mixdio");
    let mut open = vec![app.context("The app is missing")?["id"].as_str()];
    let mut found = HashSet::new();
    while let Some(id) = open.pop() {
        if !found.insert(id.context("No id")?.to_owned()) {
            continue;
        }
        for needed in nodes[&id]["deps"].as_array().into_iter().flatten() {
            let mut kinds = needed["dep_kinds"].as_array().into_iter().flatten();
            if kinds.any(|kind| kind["kind"].is_null()) {
                open.push(needed["pkg"].as_str());
            }
        }
    }
    Ok(found)
}

fn main() -> Result<()> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [target, output] = &arguments[..] else {
        anyhow::bail!("Usage: notices <target> <file>");
    };
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let answer = Command::new(cargo)
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            target,
        ])
        .output()?;
    ensure!(
        answer.status.success(),
        "{}",
        String::from_utf8_lossy(&answer.stderr)
    );
    let metadata: Value = serde_json::from_slice(&answer.stdout)?;
    let included = included(&metadata)?;
    let mut packages = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str().unwrap_or_default();
        let id = package["id"].as_str().unwrap_or_default();
        if included.contains(id) && !name.starts_with("mixdio") {
            packages.push(Package::read(package)?);
        }
    }
    packages.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));

    let mut text = format!(
        "Mixdio is licensed under the GNU General Public License, version 3; see LICENSE.md.\n\
        It includes the work of others, listed here for {target}.\n\n\
        SQLite, which keeps the library, is in the public domain.\n{RULE}\n"
    );
    // The same words are printed once, below everything they apply to.
    let mut texts: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for package in &packages {
        let title = format!("{} {}", package.name, package.version);
        writeln!(text, "{title}: {} {}", package.license, package.address)?;
        for license in package.texts()? {
            let words = license.split_whitespace().collect::<Vec<_>>().join(" ");
            let entry = texts.entry(words).or_insert_with(|| (license, Vec::new()));
            if !entry.1.contains(&title) {
                entry.1.push(title.clone());
            }
        }
    }
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/fonts");
    for font in ["Manrope", "JetBrainsMono"] {
        let license = read_text(&fonts.join(format!("LICENSE-{font}.txt")))?;
        writeln!(text, "{font}, a font: OFL-1.1")?;
        texts.insert(license.clone(), (license, vec![format!("{font}, a font")]));
    }
    let mut texts: Vec<_> = texts.into_values().collect();
    texts.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.1.cmp(&b.1)));
    for (license, users) in &texts {
        write!(text, "{RULE}\n{}\n\n{license}", users.join(", "))?;
    }
    std::fs::write(output, text)?;
    println!(
        "{} packages, {} licenses: {output}",
        packages.len(),
        texts.len()
    );
    Ok(())
}
