//! The layout of the shop page (ADR 0119): rows of items staff arranged, and how the rest stands
//! under them. Saved together with the order of all items, by staff with `shop.manage` or
//! `shop.items_arrange`; audited as `shop_layout.saved`.
//!
//! Only checked numbers and the IDs of items that exist are stored. Visitors are told only the
//! items on sale: a hidden or scheduled item in a row isn't named.

use std::collections::HashSet;

use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::{ids, shop as items_db, shop_layout as db};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    ShopLayout, ShopLayoutBlock, ShopLayoutInput, ShopLayoutRow, ShopRest, ShopRowHeight,
};
use cyex_tv_shared::permissions;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Connection;
use uuid::Uuid;

use super::{arrangement, require_item_staff, staff_rate_limited};
use crate::catalog::require_any;
use crate::errors::{self, Audit, bad, conflict, db_error, record_audit, sqlx_error};
use crate::state::AppState;

const ROWS_MAX: usize = 50;
const BLOCKS_MAX: usize = 4;
const WIDTH_MIN: i32 = 20;
/// The widths of a row add up to this.
const WIDTH_ROW: i32 = 100;
const COLUMNS_MAX: i32 = 4;
const BLOCK_ITEMS_MAX: usize = 12;

/// A row as it is checked and stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Row {
    height: ShopRowHeight,
    blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Block {
    width: i32,
    columns: i32,
    items: Vec<ItemId>,
}

/// An item's ID, written as the API writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
struct ItemId(Uuid);

impl From<ItemId> for String {
    fn from(id: ItemId) -> Self {
        ids::to_text(id.0)
    }
}

impl TryFrom<String> for ItemId {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        ids::from_text(&raw).map(Self).ok_or("not an item ID")
    }
}

/// The rows staff sent, checked: nothing out of range, and every item in one block only.
fn checked_rows(input: &ShopLayoutInput) -> ApiResult<Vec<Row>> {
    rows_of(input).ok_or_else(|| {
        bad(
            "bad_layout",
            "The layout has a row, width or group that isn't allowed, or the same item twice.",
        )
    })
}

fn rows_of(input: &ShopLayoutInput) -> Option<Vec<Row>> {
    if input.version < 0 || input.rows.len() > ROWS_MAX {
        return None;
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::with_capacity(input.rows.len());
    for row in &input.rows {
        if !(1..=BLOCKS_MAX).contains(&row.blocks.len()) {
            return None;
        }
        let mut blocks = Vec::with_capacity(row.blocks.len());
        for block in &row.blocks {
            if !(WIDTH_MIN..=WIDTH_ROW).contains(&block.width)
                || !(1..=COLUMNS_MAX).contains(&block.columns)
                || !(1..=BLOCK_ITEMS_MAX).contains(&block.item_ids.len())
            {
                return None;
            }
            let items = block
                .item_ids
                .iter()
                .map(|raw| {
                    ids::from_text(raw.trim())
                        .filter(|id| seen.insert(*id))
                        .map(ItemId)
                })
                .collect::<Option<Vec<_>>>()?;
            blocks.push(Block {
                width: block.width,
                columns: block.columns,
                items,
            });
        }
        // At most four widths of at most 100 each, so the sum can't overflow.
        if blocks.iter().map(|b| b.width).sum::<i32>() != WIDTH_ROW {
            return None;
        }
        rows.push(Row {
            height: row.height,
            blocks,
        });
    }
    Some(rows)
}

/// The rows with only the items in `keep`; blocks and rows left empty go.
fn only(rows: Vec<Row>, keep: &HashSet<Uuid>) -> Vec<Row> {
    rows.into_iter()
        .filter_map(|mut row| {
            for block in &mut row.blocks {
                block.items.retain(|id| keep.contains(&id.0));
            }
            row.blocks.retain(|b| !b.items.is_empty());
            (!row.blocks.is_empty()).then_some(row)
        })
        .collect()
}

fn rest_text(rest: ShopRest) -> &'static str {
    match rest {
        ShopRest::Shelves => "shelves",
        ShopRest::Grid => "grid",
    }
}

fn broken(err: &serde_json::Error) -> ApiError {
    tracing::error!(error = %err, "the stored shop layout can't be read");
    ApiError::internal()
}

/// What the row in the database says.
fn read(stored: &db::Stored) -> ApiResult<(ShopRest, Vec<Row>)> {
    let rest = match stored.rest.as_str() {
        "grid" => ShopRest::Grid,
        _ => ShopRest::Shelves,
    };
    let rows = Vec::<Row>::deserialize(&stored.rows).map_err(|err| broken(&err))?;
    Ok((rest, rows))
}

fn view(version: i32, rest: ShopRest, rows: Vec<Row>) -> ShopLayout {
    ShopLayout {
        version,
        rest,
        rows: rows
            .into_iter()
            .map(|row| ShopLayoutRow {
                height: row.height,
                blocks: row
                    .blocks
                    .into_iter()
                    .map(|b| ShopLayoutBlock {
                        width: b.width,
                        columns: b.columns,
                        item_ids: b.items.into_iter().map(String::from).collect(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The saved layout with the items on sale now; with `all`, every item that isn't deleted (for
/// those who see hidden items). None until staff saved one.
pub async fn layout(
    state: &AppState,
    caller: Option<&Caller>,
    all: bool,
) -> ApiResult<Option<ShopLayout>> {
    let mut conn = errors::conn(state).await?;
    if all {
        require_item_staff(&mut conn, caller).await?;
    }
    let Some(stored) = db::get(&mut conn).await.map_err(db_error)? else {
        return Ok(None);
    };
    let (rest, rows) = read(&stored)?;
    let named: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| &r.blocks)
        .flat_map(|b| &b.items)
        .map(|id| id.0)
        .collect();
    let shown = db::listed(&mut conn, &named, (!all).then(Utc::now))
        .await
        .map_err(db_error)?;
    let rows = only(rows, &shown.into_iter().collect());
    Ok(Some(view(stored.version, rest, rows)))
}

/// What the audit log keeps of a save: the layout (null before the first) and the items' order.
fn audit_json(layout: Option<(&str, &Value)>, order: &[Uuid]) -> Value {
    json!({
        "layout": layout.map(|(rest, rows)| json!({ "rest": rest, "rows": rows })),
        "order": order.iter().map(|&id| ids::to_text(id)).collect::<Vec<_>>(),
    })
}

/// Saves the layout and the order of all items in one transaction. `layout_changed`, and nothing
/// changes, when somebody saved since the version it started from.
pub async fn save(
    state: &AppState,
    caller: &Caller,
    input: &ShopLayoutInput,
) -> ApiResult<ShopLayout> {
    let rows = checked_rows(input)?;
    let order = arrangement(&input.order)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::SHOP_MANAGE, permissions::SHOP_ITEMS_ARRANGE],
    )
    .await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let old = db::lock(&mut tx).await.map_err(db_error)?;
    if old.version != input.version {
        return Err(conflict(
            "layout_changed",
            "Someone else arranged the shop meanwhile. Load it again and redo your change.",
        ));
    }
    // Every item that isn't deleted, locked: none of them can go before this commits.
    let (order_before, order_after) = items_db::arrange_items(&mut tx, &order)
        .await
        .map_err(db_error)?;
    let rows = only(rows, &order_after.iter().copied().collect());
    let rest = rest_text(input.rest);
    let stored = serde_json::to_value(&rows).map_err(|err| broken(&err))?;
    let new = db::save(&mut tx, rest, &stored, caller.account_id)
        .await
        .map_err(db_error)?;
    let before = audit_json(
        (old.version > 0).then_some((old.rest.as_str(), &old.rows)),
        &order_before,
    );
    let after = audit_json(Some((rest, &stored)), &order_after);
    if before != after {
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("shop_layout.saved", "shop", "layout").change(Some(before), Some(after)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(new.version, input.rest, rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_tv_shared::model::{ShopLayoutBlockInput, ShopLayoutRowInput};

    fn id() -> String {
        ids::to_text(ids::new_id())
    }

    fn block(width: i32, columns: i32, items: Vec<String>) -> ShopLayoutBlockInput {
        ShopLayoutBlockInput {
            width,
            columns,
            item_ids: items,
        }
    }

    fn row(blocks: Vec<ShopLayoutBlockInput>) -> ShopLayoutRowInput {
        ShopLayoutRowInput {
            height: ShopRowHeight::Large,
            blocks,
        }
    }

    fn input(rows: Vec<ShopLayoutRowInput>) -> ShopLayoutInput {
        ShopLayoutInput {
            version: 0,
            rest: ShopRest::Shelves,
            rows,
            order: vec![id()],
        }
    }

    /// One row of single items with these widths.
    fn widths(widths: &[i32]) -> ShopLayoutInput {
        input(vec![row(widths
            .iter()
            .map(|&w| block(w, 1, vec![id()]))
            .collect())])
    }

    fn refused(input: &ShopLayoutInput) {
        let err = checked_rows(input).expect_err("refused");
        assert_eq!(err.code, "bad_layout", "{input:?}");
    }

    #[test]
    fn layouts_in_range_pass() {
        for ok in [
            input(vec![]),
            widths(&[100]),
            widths(&[60, 40]),
            widths(&[20, 20, 20, 40]),
            input(vec![row(vec![block(
                100,
                4,
                (0..12).map(|_| id()).collect(),
            )])]),
            input(
                (0..50)
                    .map(|_| row(vec![block(100, 1, vec![id()])]))
                    .collect(),
            ),
        ] {
            assert_eq!(checked_rows(&ok).unwrap().len(), ok.rows.len());
        }
    }

    #[test]
    fn widths_must_fill_the_row() {
        for wrong in [
            &[] as &[i32],
            &[99],
            &[101],
            &[0],
            &[-100],
            &[19, 81],
            &[50, 49],
            &[50, 51],
            &[20, 20, 20, 20, 20],
            &[120, -20],
            // These sums wrap around to small numbers.
            &[i32::MAX, i32::MAX, 102],
            &[i32::MAX, 1, i32::MIN, 100],
            &[i32::MIN, i32::MIN, 100],
        ] {
            refused(&widths(wrong));
        }
    }

    #[test]
    fn counts_have_limits() {
        for columns in [i32::MIN, -1, 0, 5, i32::MAX] {
            refused(&input(vec![row(vec![block(100, columns, vec![id()])])]));
        }
        refused(&input(vec![row(vec![block(100, 1, vec![])])]));
        refused(&input(vec![row(vec![block(
            100,
            1,
            (0..13).map(|_| id()).collect(),
        )])]));
        refused(&input(
            (0..51)
                .map(|_| row(vec![block(100, 1, vec![id()])]))
                .collect(),
        ));
        let mut negative = widths(&[100]);
        negative.version = -1;
        refused(&negative);
    }

    #[test]
    fn items_are_ids_and_named_once() {
        for wrong in ["", " ", "nope", "' OR 1=1 --", "<b>", "123"] {
            refused(&input(vec![row(vec![block(
                100,
                1,
                vec![wrong.to_owned()],
            )])]));
        }
        let twice = id();
        refused(&input(vec![row(vec![block(
            100,
            2,
            vec![twice.clone(), twice.clone()],
        )])]));
        // Another row, and another spelling of the same ID.
        refused(&input(vec![
            row(vec![block(100, 1, vec![twice.clone()])]),
            row(vec![block(
                100,
                1,
                vec![format!(" {} ", twice.to_lowercase())],
            )]),
        ]));
    }

    #[test]
    fn stored_rows_hold_only_canonical_ids() {
        let item = id();
        let rows = checked_rows(&input(vec![row(vec![block(
            100,
            1,
            vec![format!(" {} ", item.to_lowercase())],
        )])]))
        .unwrap();
        let stored = serde_json::to_value(&rows).unwrap();
        assert_eq!(
            stored,
            json!([{ "height": "large",
                "blocks": [{ "width": 100, "columns": 1, "items": [item] }] }])
        );
        assert_eq!(Vec::<Row>::deserialize(&stored).unwrap(), rows);
    }

    #[test]
    fn what_is_not_shown_takes_its_block_and_row_along() {
        let (kept, gone) = (ids::new_id(), ids::new_id());
        let text = ids::to_text;
        let rows = checked_rows(&input(vec![
            row(vec![
                block(60, 1, vec![text(gone)]),
                block(40, 2, vec![text(kept)]),
            ]),
            row(vec![block(100, 1, vec![id()])]),
        ]))
        .unwrap();
        let left = only(rows, &HashSet::from([kept]));
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].blocks.len(), 1);
        assert_eq!(left[0].blocks[0].items, [ItemId(kept)]);
        assert_eq!(left[0].blocks[0].width, 40);
    }
}
