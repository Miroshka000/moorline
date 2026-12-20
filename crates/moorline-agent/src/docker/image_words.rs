//! The docker command of an image action, and what the policy matches for it.

use moorline_api::agent::ImageAction;

/// Where a build reads from: as the agent wrote it, or the real paths the policy checked.
pub struct BuildPaths {
    pub context: String,
    pub dockerfile: Option<String>,
}

/// What the policy matches: the image, the new name of a tag, nothing for a prune.
pub fn image_subject(action: &ImageAction) -> String {
    match action {
        ImageAction::Pull { image }
        | ImageAction::Push { image }
        | ImageAction::Remove { image, .. } => image.to_string(),
        ImageAction::Tag { target, .. } => target.to_string(),
        ImageAction::Build { tag, .. } => tag.to_string(),
        ImageAction::Prune { .. } => String::new(),
    }
}

/// The docker command of an action; a build reads from `build` (real paths) when given.
pub fn image_words(action: &ImageAction, build: Option<&BuildPaths>) -> Vec<String> {
    let words: Vec<&str> = match action {
        ImageAction::Pull { image } => vec!["docker", "pull", "--", image.as_str()],
        ImageAction::Push { image } => vec!["docker", "push", "--", image.as_str()],
        ImageAction::Remove { image, force } => {
            let mut words = vec!["docker", "rmi"];
            if *force {
                words.push("--force");
            }
            words.extend(["--", image.as_str()]);
            words
        }
        ImageAction::Tag { source, target } => {
            vec!["docker", "tag", "--", source.as_str(), target.as_str()]
        }
        ImageAction::Build {
            context_dir,
            tag,
            dockerfile,
        } => {
            let mut words = vec!["docker", "build", "--tag", tag.as_str()];
            let file = build
                .and_then(|b| b.dockerfile.as_deref())
                .or(dockerfile.as_ref().map(|f| f.as_str()));
            if let Some(file) = file {
                words.extend(["--file", file]);
            }
            let context = build.map_or(context_dir.as_str(), |b| b.context.as_str());
            words.extend(["--", context]);
            words
        }
        ImageAction::Prune { all } => {
            let mut words = vec!["docker", "image", "prune", "--force"];
            if *all {
                words.push("--all");
            }
            words
        }
    };
    words.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::shell::{ImageRef, RemotePath};

    #[test]
    fn every_action_ends_its_options_before_the_names() {
        let image = || ImageRef::new("app:1").unwrap();
        let build = ImageAction::Build {
            context_dir: RemotePath::new("/srv/app").unwrap(),
            tag: image(),
            dockerfile: Some(RemotePath::new("/srv/app/Dockerfile.prod").unwrap()),
        };
        let real = BuildPaths {
            context: "/data/app".into(),
            dockerfile: Some("/data/app/Dockerfile.prod".into()),
        };
        assert_eq!(
            image_words(&build, Some(&real)),
            [
                "docker",
                "build",
                "--tag",
                "app:1",
                "--file",
                "/data/app/Dockerfile.prod",
                "--",
                "/data/app"
            ]
        );
        let remove = ImageAction::Remove {
            image: image(),
            force: true,
        };
        assert_eq!(
            image_words(&remove, None),
            ["docker", "rmi", "--force", "--", "app:1"]
        );
        assert_eq!(image_subject(&ImageAction::Prune { all: true }), "");
    }
}
