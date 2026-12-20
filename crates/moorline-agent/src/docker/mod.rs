//! Docker tools: `docker_ps`, `docker_logs`, `docker_container_action`, `docker_images`,
//! `docker_image_action`, `docker_compose`, `docker_image_transfer`. Commands are built from
//! validated names, every word quoted; lists come from `--format '{{json .}}'`.

mod compose;
mod containers;
mod image_transfer;
mod image_words;
mod images;
mod parse;
