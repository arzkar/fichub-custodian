use fichub_metadata::models::Fanfic;

fn sanitize(s: &str) -> String {
    s.replace("/", "_").replace("\\", "_").replace(":", "_")
}

pub fn construct_filename(fic: &Fanfic, format_string: &str) -> String {
    if format_string.is_empty() {
        return format!("{} by {}.epub", sanitize(fic.title.as_deref().unwrap_or("Unknown")), sanitize(fic.author.as_deref().unwrap_or("Unknown")));
    }

    let mut result = format_string.to_string();
    result = result.replace("[title]", &sanitize(fic.title.as_deref().unwrap_or("Unknown")));
    result = result.replace("[author]", &sanitize(fic.author.as_deref().unwrap_or("Unknown")));
    result = result.replace("[chapters]", &fic.chapters.unwrap_or(0).to_string());
    result = result.replace("[id]", fic.fichub_id.as_deref().unwrap_or(""));
    result = result.replace("[language]", &sanitize(fic.language.as_deref().unwrap_or("")));
    result = result.replace("[status]", &sanitize(fic.status.as_deref().unwrap_or("")));
    result = result.replace("[rated]", &sanitize(fic.rated.as_deref().unwrap_or("")));
    
    // Fallbacks to default genres string array
    result = result.replace("[fandom]", &sanitize(fic.genre.as_deref().unwrap_or("Unknown")));
    
    if !result.ends_with(".epub") {
        result.push_str(".epub");
    }
    
    result
}
