//! The computers whose slot names nobody but their owner, which is what halo writes where an owner puts
//! model there with `PlaceOn`. Until model kept to such a list the accounts there answered every agent, so
//! as it begins to, each owner is asked whether theirs may go on: halo alone says whose calls a slot takes,
//! and an owner who meant only themselves is not overruled.
use ::program::within::{filled_by, wanted_of};
use ::program::{Error, ExecCtx, QueryCtx};
use approvals_trait::{Op as Asked, ToSign};
use store::PageRequest;

use crate::{MAX_PAGE, ON_NODE};

pub(crate) fn asked(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let Some(approvals) = filled_by::<Asked>(ctx) else {
        return Ok(None);
    };
    let (slots, next) = halo_queue::slots(ctx, moves::row(after), MAX_PAGE)?;
    for slot in slots {
        let Some(owner) = halo_queue::claimed_owner(ctx, &slot.node)? else {
            continue;
        };
        let answers_them_alone = halo_queue::terms_of(ctx, slot.id)?.callers == Some(vec![owner]);
        if !answers_them_alone || !holds_an_account(ctx, &slot.node)? {
            continue;
        }
        let Some(from) = shown_at(ctx, &slot.node)? else {
            continue;
        };
        let to_sign = ToSign {
            program: ctx.env().role(abi::role::HALO)?.clone(),
            op: abi::encode(&halo_contract::Op::PlaceFor {
                node: slot.node.clone(),
                program: ctx.env().program.clone(),
                callers: None,
            }),
            why: why(&slot.node),
            signers: vec![owner],
            from,
        };
        wanted_of(ctx, approvals.clone(), &Asked::AskToSign(to_sign));
    }
    Ok(next)
}

fn holds_an_account(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let first = PageRequest::first(1);
    let held = ON_NODE.range_of(ctx, &node.to_vec(), &first)?;
    Ok(!held.items.is_empty())
}

/// Where that computer stands in Nodes.
fn shown_at(ctx: &QueryCtx, node: &[u8]) -> Result<Option<String>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let path = ducklink::path(&halo, &["node", &abi::hex(node)]);
    let chain = crosspond_trait::this_chain(ctx);
    Ok(chain
        .zip(path)
        .and_then(|(chain, path)| ducklink::on_chain(&chain.authority(), &path)))
}

fn why(node: &[u8]) -> String {
    let computer = design::fingerprint(node);
    format!(
        "Let your agents go on using the AI accounts on your computer\nFrom this update on, the accounts on a computer answer only whom its owner names, and your computer {computer} names nobody but you. Approving lets in every agent of yours, later ones too, and whoever you lend your computers to. If you don't approve, your agents no longer use the accounts there and go on by others, if this network has any that take them. You can change it at any time in Nodes, by Change beside Models on that computer."
    )
}
