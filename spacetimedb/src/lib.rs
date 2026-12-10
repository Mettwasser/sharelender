use spacetimedb::{Identity, ReducerContext, Table, Timestamp};

pub type GroupId = u32;
pub type UserId = u32;

#[spacetimedb::table(accessor = group)]
pub struct Group {
    #[primary_key]
    pub id: GroupId,
    #[index(btree)]
    owner: UserId,
    name: String
}

#[spacetimedb::table(
    accessor = group_joins,
    index(accessor = by_group_and_user, btree(columns = [group_id, user_id]))
)]
pub struct GroupJoins {
    group_id: GroupId,
    user_id: UserId
}

#[spacetimedb::table(accessor = message, public)]
pub struct Message {
    sender: Identity,
    sent: Timestamp,
    text: String,
}

#[spacetimedb::reducer]
pub fn send_message(ctx: &ReducerContext, text: String) -> Result<(), String> {
    if text.is_empty() {
        return Err("Messages must not be empty".to_string())
    }

    ctx.db.message().insert(Message {
        sender: ctx.sender(),
        sent: ctx.timestamp,
        text
    });
    Ok(())
}