use crate::models::Fanfic;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// Compute MD5 of a file on disk. Returns lowercase hex string.
pub fn calculate_file_md5(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(format!("{:x}", md5::compute(&buf)))
}

pub fn parse_epub<P: AsRef<Path>>(path: P) -> Option<Fanfic> {
    let file = match File::open(&path) {
        Ok(f) => f,
        Err(_) => return None,
    };
    
    let mut archive = match ZipArchive::new(file) {
        Ok(a) => a,
        Err(_) => return None,
    };

    let mut fic = Fanfic::default();
    let mut is_fichub = false;

    // Scan all files ending in .htm, .html, or .xhtml
    for i in 0..archive.len() {
        let mut file = match archive.by_index(i) {
            Ok(f) => f,
            Err(_) => continue,
        };

        if !file.name().ends_with(".xhtml") && !file.name().ends_with(".html") && !file.name().ends_with(".htm") {
            continue;
        }

        let mut content = String::new();
        if file.read_to_string(&mut content).is_err() {
            continue;
        }

        // Validate Fichub signature
        if !content.contains("Exported with the assistance of") && !content.contains("FicHub.net") {
            continue;
        }

        is_fichub = true;

        let plain_text = strip_html_tags(&content);
        let lines: Vec<&str> = plain_text.lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();

        // 1. Try to find the title
        if let Some(t) = lines.first() {
            let title = t.to_string();
            // Blacklist generic titles that aren't real book titles
            let blacklisted = ["introduction", "prologue", "chapter 1", "chapters"];
            if !blacklisted.contains(&title.to_lowercase().as_str()) {
                tracing::debug!("Parser: title extracted = {:?}", title);
                fic.title = Some(title);
            } else {
                tracing::debug!("Parser: title {:?} is blacklisted, will fall back to filename", title);
            }
        }

        let mut in_description = false;
        let mut description_lines = Vec::new();

        for (idx, line) in lines.iter().enumerate() {
            if line.starts_with("By: ") {
                fic.author = Some(line.replace("By: ", "").trim().to_string());
                in_description = true; 
                continue;
            } 
            
            if line.starts_with("Status: ") {
                fic.status = Some(line.replace("Status: ", "").trim().to_string());
                in_description = false;
            } else if line.starts_with("Published: ") {
                fic.created = Some(line.replace("Published: ", "").trim().to_string());
            } else if line.starts_with("Updated: ") {
                fic.fic_last_updated = Some(line.replace("Updated: ", "").trim().to_string());
            } else if line.starts_with("Words: ") {
                if let Ok(w) = line.replace("Words: ", "").replace(",", "").trim().parse::<i32>() {
                    fic.words = Some(w);
                }
            } else if line.starts_with("Chapters: ") {
                if let Ok(c) = line.replace("Chapters: ", "").trim().parse::<i32>() {
                    fic.chapters = Some(c);
                }
            } else if line.starts_with("Rated: ") {
                let parts: Vec<&str> = line.split('-').map(|p| p.trim()).collect();
                for part in parts {
                    if part.starts_with("Rated: ") {
                         fic.rated = Some(part.replace("Rated: ", "").trim().to_string());
                    } else if part.starts_with("Language: ") {
                         fic.language = Some(part.replace("Language: ", "").trim().to_string());
                    } else if part.starts_with("Genre: ") {
                         fic.genre = Some(part.replace("Genre: ", "").trim().to_string());
                    } else if part.starts_with("Characters: ") {
                         fic.characters = Some(part.replace("Characters: ", "").trim().to_string());
                    } else if part.starts_with("Reviews: ") {
                         if let Ok(v) = part.replace("Reviews: ", "").trim().parse::<i32>() { fic.reviews = Some(v); }
                    } else if part.starts_with("Favs: ") {
                         if let Ok(v) = part.replace("Favs: ", "").trim().parse::<i32>() { fic.favs = Some(v); }
                    } else if part.starts_with("Follows: ") {
                         if let Ok(v) = part.replace("Follows: ", "").trim().parse::<i32>() { fic.follows = Some(v); }
                    }
                }
            } else if line.contains("Original source:") {
                // More robust check for the URL on same line or next line
                if let Some(src) = line.split("Original source:").nth(1).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    tracing::debug!("Parser: source URL found (inline) = {:?}", src);
                    fic.source = Some(src.to_string());
                } else if let Some(src) = lines.get(idx + 1).filter(|s| s.starts_with("http")) {
                    tracing::debug!("Parser: source URL found (next line) = {:?}", src);
                    fic.source = Some(src.to_string());
                } else {
                    tracing::debug!("Parser: 'Original source:' line found but URL could not be extracted. Line: {:?}", line);
                }
            } else if in_description {
                description_lines.push(*line);
            }
        }
        
        if !description_lines.is_empty() {
            fic.description = Some(description_lines.join("\n"));
        }
        
        break; 
    }

    // 2. Fallback: If title is still missing/generic, use filename
    if fic.title.is_none() {
        let name = path.as_ref().file_stem()?.to_string_lossy().to_string();
        // Prettify filename (replace underscores/dashes with spaces)
        let pretty = name.replace('_', " ").replace('-', " ");
        tracing::debug!("Parser: title fallback to filename = {:?}", pretty);
        fic.title = Some(pretty);
    }
    if fic.source.is_none() {
        tracing::warn!("Parser: no source URL found in {:?}", path.as_ref().file_name());
    }

    if is_fichub {
        Some(fic)
    } else {
        None
    }
}

fn strip_html_tags(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut in_tag = false;
    for c in input.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            output.push(c);
        }
    }
    output
}
