//! The docker panel's rows: containers with the actions that fit their state, and images.

use super::parse::created_at;
use super::view::{Danger, DockerPanel};
use crate::common::{element_id, format};
use crate::look::{
    IconName, SoftButton, Touch, icon_button, mono_text, quiet_text, row_end, row_line, row_note,
    table_row, unfold,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div,
};
use gpui_component::ActiveTheme;
use moorline_api::agent::{Container, ContainerAction, DockerImage};
use rust_i18n::t;

impl DockerPanel {
    /// A list row that selects itself on click.
    fn row_base(
        &self,
        id: &str,
        index: usize,
        touch: &Touch,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = self.cursor == Some(index);
        table_row(element_id(id, index), selected, touch, cx).on_click(cx.listener(
            move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            },
        ))
    }

    /// Name and status, then the image, then ports and compose project; the actions show in
    /// place of the status.
    pub(super) fn render_container(
        &self,
        index: usize,
        container: &Container,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let color = match container.state.as_str() {
            "running" => theme.success,
            "paused" => theme.warning,
            _ => theme.muted_foreground,
        };
        let status = quiet_text(container.status.clone(), cx).text_color(color);
        let asked = self.danger.as_ref().is_some_and(
            |danger| matches!(danger, Danger::Container { name, .. } if *name == container.name),
        );
        let where_to = ports_and_project(container);
        let details = row_note()
            .child(mono_text(container.image.clone(), cx).text_xs())
            .when(!where_to.is_empty(), |note| {
                note.child(quiet_text(where_to, cx))
            });
        let question = asked.then(|| self.render_danger(cx)).flatten();
        let selected = self.cursor == Some(index);
        let buttons = self.container_buttons(index, container, cx);
        let touch = Touch::default();
        let end = row_end(&touch, selected, Some(status.into_any_element()), buttons);
        self.row_base("container-row", index, &touch, cx)
            .child(row_line().child(name(container.name.clone())).child(end))
            .child(details)
            .child(unfold("question", question))
            .into_any_element()
    }

    /// Logs, then what fits the state: start a stopped one; restart, pause or stop a running
    /// one; resume a paused one; remove a stopped one.
    fn container_buttons(
        &self,
        index: usize,
        container: &Container,
        cx: &mut Context<Self>,
    ) -> Vec<SoftButton> {
        let actions = match container.state.as_str() {
            "running" => vec![
                (
                    IconName::RotateCw,
                    "docker.restart",
                    ContainerAction::Restart,
                ),
                (IconName::Pause, "docker.pause", ContainerAction::Pause),
                (IconName::Square, "docker.stop", ContainerAction::Stop),
            ],
            "paused" => vec![(IconName::Play, "docker.unpause", ContainerAction::Unpause)],
            _ => vec![
                (IconName::Play, "docker.start", ContainerAction::Start),
                (IconName::Trash, "common.delete", ContainerAction::Remove),
            ],
        };
        let logs_name = container.name.clone();
        let logs = named_button("container-logs", index, IconName::FileText, "docker.logs")
            .on_click(cx.listener(move |this, _, _, cx| this.show_logs(logs_name.clone(), cx)));
        let actions = actions.into_iter().map(|(icon, tip, action)| {
            let name = container.name.clone();
            named_button(&format!("container-{action:?}"), index, icon, tip).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.container_action(name.clone(), action.clone(), false, cx)
                },
            ))
        });
        [logs].into_iter().chain(actions).collect()
    }

    /// `repository:tag` and its size, then when it was made and its id.
    pub(super) fn render_image(
        &self,
        index: usize,
        image: &DockerImage,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reference = Self::image_ref(image);
        let created = match created_at(&image.created) {
            Some(at) => format::date(at),
            None => image.created.clone(),
        };
        let asked = matches!(&self.danger, Some(Danger::RemoveImage(asked)) if *asked == reference);
        let removing = reference.clone();
        let remove = named_button("image-remove", index, IconName::Trash, "common.delete")
            .on_click(
                cx.listener(move |this, _, _, cx| this.remove_image(removing.clone(), false, cx)),
            );
        let size = quiet_text(image.size.clone(), cx).into_any_element();
        let question = asked.then(|| self.render_danger(cx)).flatten();
        let selected = self.cursor == Some(index);
        let touch = Touch::default();
        let end = row_end(&touch, selected, Some(size), vec![remove]);
        self.row_base("image-row", index, &touch, cx)
            .child(
                row_line()
                    .child(mono_text(reference, cx).flex_1())
                    .child(end),
            )
            .child(row_note().child(quiet_text(format!("{created} · {}", image.id), cx)))
            .child(unfold("question", question))
            .into_any_element()
    }
}

/// An icon button of a row; its id is also its test selector.
fn named_button(name: &str, index: usize, icon: IconName, tip: &str) -> SoftButton {
    let id = element_id(name, index);
    let selector = id.to_string();
    icon_button(id, icon, t!(tip).into_owned()).debug_selector(move || selector)
}

fn name(name: String) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_weight(FontWeight::MEDIUM)
        .child(name)
}

/// `ports · compose project`, leaving out what is empty.
fn ports_and_project(container: &Container) -> String {
    let ports = (!container.ports.is_empty()).then(|| container.ports.clone());
    let project = container
        .compose_project
        .as_ref()
        .map(|project| t!("docker.compose", project = project).into_owned());
    ports
        .into_iter()
        .chain(project)
        .collect::<Vec<_>>()
        .join(" · ")
}
