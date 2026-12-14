use crate::scene::{Align, Layout, Node, Sample};
use anyhow::Result;
use skia_safe::Rect;
use taffy::prelude::{
    AlignItems, AvailableSpace, FlexDirection, JustifyContent, Size, Style, TaffyTree, length,
};

pub fn arrange(
    parent: Option<&Node>,
    width: f32,
    height: f32,
    items: &[(&Node, Sample, f32, f32)],
) -> Result<Vec<Rect>> {
    let (parent, direction) = match parent.map(|p| (&p.layout, p)) {
        Some((Layout::Row, p)) => (p, FlexDirection::Row),
        Some((Layout::Column, p)) => (p, FlexDirection::Column),
        Some((Layout::Free, _)) | None => {
            let pad = parent.map_or(0.0, |p| p.padding);
            return Ok(items
                .iter()
                .map(|&(node, t, w, h)| {
                    Rect::from_xywh(pad + node.x.sample(t), pad + node.y.sample(t), w, h)
                })
                .collect());
        }
    };

    let mut tree = TaffyTree::<()>::with_capacity(items.len() + 1);
    // Preserve subpixel motion as animated dimensions change.
    tree.disable_rounding();
    let mut children = Vec::with_capacity(items.len());
    for &(_, _, w, h) in items {
        children.push(tree.new_leaf(Style {
            size: Size::from_lengths(w, h),
            flex_shrink: 0.0,
            ..Default::default()
        })?);
    }

    let size = Size { width, height };
    let container = tree.new_with_children(
        Style {
            size: size.map(length),
            flex_direction: direction,
            padding: length(parent.padding),
            gap: length(parent.gap),
            align_items: Some(match parent.align {
                Align::Start => AlignItems::Start,
                Align::Center => AlignItems::Center,
                Align::End => AlignItems::End,
            }),
            justify_content: Some(match parent.justify {
                Align::Start => JustifyContent::Start,
                Align::Center => JustifyContent::Center,
                Align::End => JustifyContent::End,
            }),
            ..Default::default()
        },
        &children,
    )?;
    tree.compute_layout(container, size.map(AvailableSpace::Definite))?;

    children
        .into_iter()
        .zip(items)
        .map(|(id, &(node, t, _, _))| {
            let layout = tree.layout(id)?;
            Ok(Rect::from_xywh(
                layout.location.x + node.x.sample(t),
                layout.location.y + node.y.sample(t),
                layout.size.width,
                layout.size.height,
            ))
        })
        .collect()
}
