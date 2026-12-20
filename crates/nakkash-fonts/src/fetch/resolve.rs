//! [`Fetcher`]: from the faces a scene asks for to a [`Lock`].
//!
//! A face is asked for as a render asks for it ([`FontAsk`]): by a PostScript
//! name, or by family, weight and slant. Which files may hold it is a guess
//! from their names; which face a file holds is read from the file's own
//! `name` table, and the face a fetch keeps is the one the render's own
//! lookup ([`FontSet::lookup`]) finds among the files it locks ([D61]).
//!
//! [D61]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use nakkash_text::{FontAsk, FontSet};
use serde::{Serialize, Serializer};

use super::http::Http;
use super::releases::{self, Release, RemoteFile};
use super::sources::{Source, Sources};
use crate::{Cache, FontFile, Judge, Lock, LockedFont, Origin, Score, Sha256};

/// What to resolve.
pub struct Request<'a> {
    /// The faces wanted, as a scene's text asks for them.
    pub fonts: Vec<FontAsk>,
    /// Evidence of the files a project was made with; without it, each
    /// family takes the newest release that has its faces.
    pub judge: Option<&'a mut dyn Judge>,
    /// Only releases whose tag or commit starts with this, if given.
    pub release: Option<String>,
}

/// What a resolution found.
#[derive(Debug, Clone)]
pub struct Resolution {
    /// The faces found and their files.
    pub lock: Lock,
    /// The release each family takes, and why.
    pub choices: Vec<Choice>,
    /// The faces no open source has.
    pub unresolved: Vec<Unresolved>,
}

/// The release one family takes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    /// The family, by the prefix of its PostScript names.
    pub family: String,
    /// The release, as its source shows it.
    pub release: String,
    /// The candidates (a flavour of a release with the faces) considered.
    pub candidates: usize,
    /// Its score against the evidence, where there was evidence.
    pub score: Option<Score>,
}

/// A face that was not found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unresolved {
    /// The face, as its [`FontAsk`] shows it: `IBM Plex Mono 500`.
    pub font: String,
    /// Why, with what the family offers where its files were read, so the
    /// scene's font can be corrected.
    #[serde(serialize_with = "as_text")]
    pub why: Diagnostic,
}

/// A diagnostic as the text it shows.
fn as_text<S: Serializer>(
    diagnostic: &Diagnostic,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_str(diagnostic)
}

/// Finds font files and keeps them in a [`Cache`].
pub struct Fetcher {
    http: Http,
    cache: Cache,
    sources: Sources,
    progress: Box<dyn FnMut(&str)>,
}

/// A font file of a release, downloaded and read.
struct Read {
    release: Arc<Release>,
    file: RemoteFile,
    bytes: Vec<u8>,
    sha256: Sha256,
    /// Its faces, as its `name` table gives them.
    faces: FontSet,
}

/// A face of a file that was read.
#[derive(Clone)]
struct Found {
    read: Arc<Read>,
    /// Its index among the file's faces.
    face: usize,
}

impl Found {
    /// Its entry in a lock.
    fn locked(&self) -> LockedFont {
        let read = &self.read;
        let face = &read.faces.faces()[self.face];
        LockedFont {
            postscript: face.postscript_name.clone(),
            family: face.family.clone(),
            version: face.version.clone(),
            licence: read.release.licence,
            source: Origin {
                repository: read.release.repository.clone(),
                reference: read.release.reference.clone(),
                path: read.file.path.clone(),
            },
            sha256: read.sha256,
            size: read.bytes.len() as u64,
        }
    }
}

/// Files loaded into one set in order, as a render loads them, and which
/// file each face came from.
#[derive(Default)]
struct Loaded {
    faces: FontSet,
    /// Each file, with the index after its last face.
    files: Vec<(usize, Arc<Read>)>,
}

impl Loaded {
    /// Adds the faces of `read` after the ones there are.
    fn add(&mut self, read: &Arc<Read>) {
        self.faces.extend(read.faces.faces().iter().cloned());
        self.files.push((self.faces.faces().len(), read.clone()));
    }

    /// The face `ask` finds, as a render finds it ([`FontSet::lookup`]),
    /// and the file it is in.
    fn find(&self, ask: &FontAsk) -> Option<Found> {
        let index = self.faces.lookup(ask).ok()?;
        let file = self.files.partition_point(|(end, _)| *end <= index);
        let start = file.checked_sub(1).map_or(0, |before| self.files[before].0);
        self.files.get(file).map(|(_, read)| Found {
            read: read.clone(),
            face: index - start,
        })
    }
}

/// A flavour of a release, downloaded: the face it holds for each ask, by
/// the ask's index.
#[derive(Clone)]
struct Candidate {
    release: Arc<Release>,
    faces: BTreeMap<usize, Found>,
}

impl Candidate {
    /// Its folder and extension, as the report shows it.
    fn flavour(&self) -> String {
        let path = self
            .faces
            .values()
            .next()
            .map_or("", |f| f.read.file.path.as_str());
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        match folder.is_empty() {
            true => extension.to_owned(),
            false => format!("{folder}/*.{extension}"),
        }
    }
}

/// One family being resolved: its sources and releases, read as far as
/// needed, and the candidates found so far.
struct FamilyWork {
    prefix: String,
    asks: Vec<FontAsk>,
    sources: Vec<Source>,
    /// Releases listed but not yet downloaded, in order.
    pending: VecDeque<Arc<Release>>,
    candidates: Vec<Candidate>,
    /// The candidates' files, to leave out a candidate with an earlier one's.
    seen: BTreeSet<Vec<(usize, Sha256)>>,
    chosen: Option<usize>,
    /// The first release read and its files.
    newest: Option<(Arc<Release>, Vec<RemoteFile>)>,
    /// The faces read from the first release whose files had any: what an
    /// error lists as the family's.
    offered: Option<(Arc<Release>, Loaded)>,
}

impl FamilyWork {
    /// The names its asks give, as evidence names its fonts.
    fn names(&self) -> Vec<String> {
        self.asks.iter().map(|ask| ask.name.clone()).collect()
    }

    /// Whether reading older releases cannot help: a candidate holds every
    /// face asked for, but those of a family whose faces were read at other
    /// weights or slants only. The newest release with a family's files
    /// says which faces the family has, so a weight it lacks is not looked
    /// for further back; a face asked for by a PostScript name that no file
    /// had yet is.
    fn found_all(&self) -> bool {
        let held = |i: usize| self.candidates.iter().any(|c| c.faces.contains_key(&i));
        let lacking = |i: usize| {
            !held(i)
                && self
                    .offered
                    .as_ref()
                    .is_some_and(|(_, offered)| offered.faces.has_family(&self.asks[i].name))
        };
        let needed: Vec<usize> = (0..self.asks.len()).filter(|&i| !lacking(i)).collect();
        needed.is_empty()
            || self
                .candidates
                .iter()
                .any(|c| needed.iter().all(|i| c.faces.contains_key(i)))
    }
}

impl Fetcher {
    /// A fetcher that keeps files in `cache` and finds them in `sources`.
    pub fn new(cache: Cache, sources: Sources) -> Self {
        Self {
            http: Http::new(cache.clone()),
            cache,
            sources,
            progress: Box::new(|_| {}),
        }
    }

    /// Calls `progress` with a line for each step that takes time.
    #[must_use]
    pub fn with_progress(mut self, progress: impl FnMut(&str) + 'static) -> Self {
        self.progress = Box::new(progress);
        self
    }

    /// How many files this fetcher has downloaded.
    pub fn downloaded(&self) -> usize {
        self.http.downloaded.load(Ordering::Relaxed)
    }

    /// Makes sure the cache has every file `lock` names, downloading the
    /// missing ones from their origin.
    ///
    /// # Errors
    /// A diagnostic when a file cannot be downloaded or its bytes do not
    /// have the hash the lock pins.
    pub fn install(&mut self, lock: &Lock) -> Result<()> {
        let mut done = BTreeSet::new();
        for font in &lock.fonts {
            if !done.insert(font.sha256) || self.cache.get(&font.sha256)?.is_some() {
                continue;
            }
            let url = releases::url(&font.source);
            (self.progress)(&format!("downloading {url}"));
            let bytes = self
                .http
                .get(&url)?
                .ok_or_else(|| Diagnostic::new(Kind::Missing, format!("{url} is gone")))?;
            self.http.downloaded.fetch_add(1, Ordering::Relaxed);
            let found = Sha256::of(&bytes);
            if found != font.sha256 {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "{url} hashes to {found}, not to {} as the lock pins for `{}`",
                        font.sha256, font.postscript
                    ),
                ));
            }
            self.cache.put(&bytes)?;
        }
        Ok(())
    }

    /// Resolves `request`: for each family, the release whose files have
    /// its faces and, with a judge, best match the evidence.
    ///
    /// Releases are read and downloaded only as far as needed: without a
    /// judge, up to the first candidate with every face; with one, until a
    /// release's best candidate sets every glyph the evidence stores as it
    /// was stored, or there are no more. The lock then holds, for each
    /// face asked for, the face a render finds among the locked files.
    ///
    /// # Errors
    /// A diagnostic when a source cannot be listed or a file downloaded, or
    /// one from the judge.
    pub fn resolve(&mut self, request: Request<'_>) -> Result<Resolution> {
        let Request {
            fonts,
            judge,
            release,
        } = request;
        let mut by_family: BTreeMap<String, Vec<FontAsk>> = BTreeMap::new();
        for ask in fonts {
            let asks = by_family.entry(Sources::prefix(&ask.name)).or_default();
            if !asks.contains(&ask) {
                asks.push(ask);
            }
        }
        let mut unresolved = Vec::new();
        let mut work = Vec::new();
        for (prefix, asks) in by_family {
            let sources = self.sources.of(&prefix, &self.http)?;
            if sources.is_empty() {
                let why = Diagnostic::new(
                    Kind::Missing,
                    format!("no open-licensed source has the family `{prefix}`"),
                );
                unresolved.extend(asks.iter().map(|ask| Unresolved {
                    font: ask.to_string(),
                    why: why.clone(),
                }));
                continue;
            }
            let mut family = FamilyWork {
                prefix,
                asks,
                sources,
                pending: VecDeque::new(),
                candidates: Vec::new(),
                seen: BTreeSet::new(),
                chosen: None,
                newest: None,
                offered: None,
            };
            // Until the evidence says otherwise: the first candidate with every face
            // there is, else the first with the most.
            while !family.found_all() && self.more(&mut family, release.as_deref())? {}
            let most = family.candidates.iter().map(|c| c.faces.len()).max();
            family.chosen =
                most.and_then(|most| family.candidates.iter().position(|c| c.faces.len() == most));
            work.push(family);
        }
        let mut scores = vec![None; work.len()];
        if let Some(judge) = judge {
            // A family without a candidate has nothing to judge.
            let judged: Vec<usize> = (0..work.len())
                .filter(|&i| work[i].chosen.is_some())
                .collect();
            for i in judged {
                let (best, score) = self.best(&mut work, i, judge, release.as_deref())?;
                work[i].chosen = Some(best);
                scores[i] = Some(score);
            }
        }
        let lock = settle(&work);
        let mut choices = Vec::new();
        for (family, score) in work.iter_mut().zip(scores) {
            let candidate = family.chosen.map(|i| family.candidates[i].clone());
            for i in 0..family.asks.len() {
                if candidate.as_ref().is_some_and(|c| c.faces.contains_key(&i)) {
                    continue;
                }
                let why = self.why(family, i)?;
                unresolved.push(Unresolved {
                    font: family.asks[i].to_string(),
                    why,
                });
            }
            if let Some(candidate) = candidate {
                choices.push(Choice {
                    family: family.prefix.clone(),
                    release: candidate.release.label.clone(),
                    candidates: family.candidates.len(),
                    score,
                });
            }
        }
        Ok(Resolution {
            lock,
            choices,
            unresolved,
        })
    }

    /// Why ask `i` of `family` was not found: what the family offers, where
    /// any of its files were read, else that no file of it was found.
    fn why(&mut self, family: &mut FamilyWork, i: usize) -> Result<Diagnostic> {
        if family.offered.is_none() {
            self.survey(family)?;
        }
        let ask = &family.asks[i];
        Ok(match &family.offered {
            Some((release, offered)) => match offered.faces.lookup(ask) {
                Err(offer) => offer.under(Place::other(release.label.clone())),
                // Another flavour of the release has it, or another release.
                Ok(_) => Diagnostic::new(
                    Kind::Missing,
                    format!(
                        "{} has this face only in files apart from those the family's other faces were locked from",
                        release.label
                    ),
                ),
            },
            None => Diagnostic::new(
                Kind::Missing,
                format!(
                    "no release of the sources of `{}` has a file of the family or one named for `{ask}`",
                    family.prefix
                ),
            ),
        })
    }

    /// Reads the files of `family` its newest release has, by their names,
    /// when nothing asked for named any: what the family offers, for an
    /// error to list.
    fn survey(&mut self, family: &mut FamilyWork) -> Result<()> {
        let Some((release, files)) = family.newest.clone() else {
            return Ok(());
        };
        let files = Release::family_files(&files, &family.prefix);
        let read = self.read_all(&release, &files.iter().collect::<Vec<_>>())?;
        family.offered = loaded(&files, &read).map(|offered| (release, offered));
        Ok(())
    }

    /// The candidate of family `i` the judge scores best, the others' kept
    /// as chosen, and its score. Reads releases until a release's best
    /// candidate is exact, or sets every stored glyph as stored.
    fn best(
        &mut self,
        work: &mut [FamilyWork],
        i: usize,
        judge: &mut dyn Judge,
        only: Option<&str>,
    ) -> Result<(usize, Score)> {
        let mut best: Option<(usize, Score)> = None;
        let mut scored = 0;
        loop {
            // Whether the release just read has a candidate that sets every stored glyph.
            let mut glyphs_held = false;
            let read = work[i].candidates.len() - scored;
            while scored < work[i].candidates.len() {
                let score = self.score(work, i, scored, judge)?;
                glyphs_held |= score.holds_glyphs();
                if best.as_ref().is_none_or(|(_, b)| score.rank(b).is_lt()) {
                    best = Some((scored, score));
                }
                scored += 1;
            }
            // Releases whose glyphs match the evidence come in a run, from the
            // version it was made with to the next that renumbered glyphs: read on
            // until the run ends, then keep its best.
            let run_ended =
                read > 0 && !glyphs_held && best.as_ref().is_some_and(|(_, b)| b.holds_glyphs());
            let exact = best.as_ref().is_some_and(|(_, b)| b.is_exact());
            if exact || run_ended || !self.more(&mut work[i], only)? {
                break;
            }
        }
        Ok(best.expect("a family being judged has a candidate"))
    }

    /// The judge's score of candidate `c` of family `i`, with the other
    /// families' chosen candidates.
    fn score(
        &mut self,
        work: &[FamilyWork],
        i: usize,
        c: usize,
        judge: &mut dyn Judge,
    ) -> Result<Score> {
        let candidate = &work[i].candidates[c];
        let mut files: Vec<(String, &Read)> = Vec::new();
        let mut seen = BTreeSet::new();
        let others = work
            .iter()
            .enumerate()
            .filter(|&(j, _)| j != i)
            .filter_map(|(_, other)| other.chosen.map(|c| &other.candidates[c]));
        for chosen in std::iter::once(candidate).chain(others) {
            for found in chosen.faces.values() {
                if seen.insert(found.read.sha256) {
                    let name = format!("{} {}", chosen.release.label, found.read.file.path);
                    files.push((name, &found.read));
                }
            }
        }
        let files: Vec<FontFile<'_>> = files
            .iter()
            .map(|(name, read)| FontFile {
                name,
                bytes: read.bytes.as_slice(),
            })
            .collect();
        let score = Score::of(&judge.judge(&files)?, &work[i].names());
        (self.progress)(&format!(
            "{} {}: {} of {} stored glyphs differ, {} of {} lines off, {:.2} px",
            candidate.release.label,
            candidate.flavour(),
            score.lines.glyphs_differ,
            score.lines.glyphs,
            score.lines.lines_failing,
            score.lines.lines,
            score.lines.off
        ));
        Ok(score)
    }

    /// Reads the family's next release, listing its next source first when
    /// none is pending, and adds its candidates. False when there are no
    /// more releases.
    fn more(&mut self, family: &mut FamilyWork, only: Option<&str>) -> Result<bool> {
        let release = loop {
            if let Some(release) = family.pending.pop_front() {
                break release;
            }
            if family.sources.is_empty() {
                return Ok(false);
            }
            let source = family.sources.remove(0);
            (self.progress)(&format!(
                "listing the releases of {} in {source}",
                family.prefix
            ));
            family.pending.extend(
                releases::releases(&self.http, &source)?
                    .into_iter()
                    .filter(|r| only.is_none_or(|only| r.reference.starts_with(only)))
                    .map(Arc::new),
            );
        };
        let listed = release.files(&self.http)?;
        let picks = Release::candidates(&listed, &family.asks);
        if family.newest.is_none() {
            family.newest = Some((release.clone(), listed));
        }
        // Every file of the release once, all at once: downloads overlap.
        let mut files: Vec<&RemoteFile> = picks
            .iter()
            .flat_map(|pick| pick.iter().flat_map(|(_, files)| files))
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.dedup_by(|a, b| a.path == b.path);
        let by_path = self.read_all(&release, &files)?;
        if family.offered.is_none() {
            let read: Vec<RemoteFile> = files.iter().map(|&f| f.clone()).collect();
            family.offered = loaded(&read, &by_path).map(|offered| (release.clone(), offered));
        }
        for pick in &picks {
            let faces: BTreeMap<usize, Found> = pick
                .iter()
                .filter_map(|(i, files)| {
                    let found = loaded(files, &by_path)?.find(&family.asks[*i])?;
                    Some((*i, found))
                })
                .collect();
            let identity: Vec<(usize, Sha256)> =
                faces.iter().map(|(i, f)| (*i, f.read.sha256)).collect();
            if !faces.is_empty() && family.seen.insert(identity) {
                family.candidates.push(Candidate {
                    release: release.clone(),
                    faces,
                });
            }
        }
        Ok(true)
    }

    /// Downloads `files` of `release`, or takes them from the cache, all at
    /// once, and reads their faces: each by its path, leaving out a file
    /// that is gone or not a font.
    fn read_all(
        &mut self,
        release: &Arc<Release>,
        files: &[&RemoteFile],
    ) -> Result<BTreeMap<String, Arc<Read>>> {
        let read: Vec<Result<Option<Read>>> = thread::scope(|scope| {
            let handles: Vec<_> = files
                .iter()
                .map(|&file| {
                    let (http, cache) = (&self.http, &self.cache);
                    scope.spawn(move || read(http, cache, release.clone(), file))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a download thread does not panic"))
                .collect()
        });
        let mut by_path = BTreeMap::new();
        for (file, read) in files.iter().zip(read) {
            if let Some(read) = read? {
                by_path.insert(file.path.clone(), Arc::new(read));
            }
        }
        for line in self.http.take_notes() {
            (self.progress)(&line);
        }
        Ok(by_path)
    }
}

/// The files among `files` that were read, loaded in their order; none
/// when they hold no face.
fn loaded(files: &[RemoteFile], read: &BTreeMap<String, Arc<Read>>) -> Option<Loaded> {
    let mut loaded = Loaded::default();
    for read in files.iter().filter_map(|file| read.get(&file.path)) {
        loaded.add(read);
    }
    (!loaded.faces.faces().is_empty()).then_some(loaded)
}

/// The lock of the chosen candidates, with, for each face asked for, the
/// face a render finds among the locked files when it loads them in the
/// lock's order ([`Lock::files`]). That face may be in another locked file
/// than the one found for the ask alone; its entry is added, so the lock
/// names the face the render sets.
fn settle(work: &[FamilyWork]) -> Lock {
    let chosen: Vec<(&FamilyWork, &Candidate)> = work
        .iter()
        .filter_map(|family| family.chosen.map(|c| (family, &family.candidates[c])))
        .collect();
    let found = chosen
        .iter()
        .flat_map(|(_, candidate)| candidate.faces.values());
    let mut entries: Vec<LockedFont> = found.clone().map(Found::locked).collect();
    let by_hash: BTreeMap<Sha256, &Arc<Read>> = found
        .map(|found| (found.read.sha256, &found.read))
        .collect();
    let mut locked = Loaded::default();
    for font in Lock::new(entries.clone()).files() {
        if let Some(read) = by_hash.get(&font.sha256) {
            locked.add(read);
        }
    }
    for (family, candidate) in &chosen {
        let asks = candidate.faces.keys().map(|i| &family.asks[*i]);
        entries.extend(asks.filter_map(|ask| locked.find(ask)).map(|f| f.locked()));
    }
    Lock::new(entries)
}

/// `file` of `release`, from the cache or downloaded into it, or none when
/// it is gone or not a font.
fn read(
    http: &Http,
    cache: &Cache,
    release: Arc<Release>,
    file: &RemoteFile,
) -> Result<Option<Read>> {
    let origin = Origin {
        repository: release.repository.clone(),
        reference: release.reference.clone(),
        path: file.path.clone(),
    };
    let url = releases::url(&origin);
    let Some(bytes) = download(http, cache, &url, file.sha256)? else {
        return Ok(None);
    };
    let mut faces = FontSet::new();
    if faces.add_bytes(bytes.clone(), &url).is_err() {
        http.tell(format!("{url} is not a font; passed over"));
        return Ok(None);
    }
    Ok(Some(Read {
        release,
        file: file.clone(),
        sha256: Sha256::of(&bytes),
        bytes,
        faces,
    }))
}

/// The bytes at `url`, from the cache when the listing's hash or the
/// file's entity tag names a file it has.
fn download(
    http: &Http,
    cache: &Cache,
    url: &str,
    listed: Option<Sha256>,
) -> Result<Option<Vec<u8>>> {
    let mut known = listed.or_else(|| http.recall(url)?.parse().ok());
    let mut etag = None;
    if known.is_none() {
        let Some(head) = http.head_immutable(url)? else {
            return Ok(None);
        };
        etag = head.etag.map(|tag| format!("etag {tag}"));
        known = etag
            .as_deref()
            .and_then(|key| http.recall(key)?.parse().ok());
    }
    if let Some(hash) = known
        && let Some(bytes) = cache.get(&hash)?
    {
        return Ok(Some(bytes));
    }
    let Some(bytes) = http.get(url)? else {
        return Ok(None);
    };
    http.downloaded.fetch_add(1, Ordering::Relaxed);
    http.tell(format!("downloaded {url}"));
    let hash = cache.put(&bytes)?;
    if listed.is_some_and(|listed| listed != hash) {
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("{url} hashes to {hash}, not to what its listing says"),
        ));
    }
    http.note(url, &hash.to_string())?;
    if let Some(key) = etag {
        http.note(&key, &hash.to_string())?;
    }
    Ok(Some(bytes))
}

#[cfg(test)]
#[path = "../../tests/unit/fetch/resolve.rs"]
mod tests;
