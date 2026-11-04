//! Adapt the verified roster to the characters this slice actually paints.
use crate::{
    Town,
    navigation::Talk,
    village::{Key, Point},
    village_data as data,
    village_ui::Resident,
};

pub(crate) use crate::village_refresh::Live;

impl Town {
    pub(crate) fn assemble_village(&mut self, snapshot: &data::Snapshot) {
        self.runtime.village.scene = Some(snapshot.clone());
        self.runtime.resident_metadata.members(&snapshot.agents);
        let mut plan = self.runtime.resident_metadata.plan();
        // Preserve the placement contract while owner metadata is unavailable.
        if plan.placements.is_empty() && plan.overflow.is_empty() {
            let unresolved = snapshot
                .agents
                .iter()
                .filter(|a| a.account != 0 && a.standing != data::Standing::Revoked)
                .map(|a| (a.account, crate::resident_seats::Status::Unresolved))
                .collect();
            plan = crate::resident_seats::plan(&unresolved, &Default::default());
        }
        let mut residents = Vec::new();
        for agent in snapshot
            .agents
            .iter()
            .filter(|a| a.standing != data::Standing::Revoked)
        {
            let Some(placement) = plan.placements.get(&agent.account) else {
                continue;
            };
            let mut actions = vec![("Talk".into(), Talk::Direct(agent.account))];
            for conversation in &agent.conversations {
                let action = Talk::Place(conversation.place.clone());
                if conversation.bound
                    && action
                        .link(&self.runtime.session.chain_id, self.runtime.session.account)
                        .is_some()
                {
                    actions.push((
                        format!("Conversation {} · {}", conversation.id, conversation.place),
                        action,
                    ));
                }
            }
            let resident = Resident {
                key: Key::Agent(agent.account),
                feet: Point::new(placement.slot.feet.0, placement.slot.feet.1),
                name: format!("{} · #{}", agent.name, agent.account),
                account_name: Some(agent.name.clone()),
                actions,
                // Phaser paints one chief. Unpainted GPUI crowd clones cannot
                // create additional proximity targets around that character.
                offsets: vec![Point::new(0, 0)],
            };
            if resident.is_chief() {
                residents.push(resident);
            }
        }
        self.runtime.village.resident_status = if plan.provisional() {
            format!(
                "{} resident records unresolved · placement provisional",
                plan.unresolved.len()
            )
        } else {
            String::new()
        };
        let rejected = self.runtime.resident_metadata.errors().count();
        if rejected != 0 {
            if !self.runtime.village.resident_status.is_empty() {
                self.runtime.village.resident_status.push_str(" · ");
            }
            self.runtime.village.resident_status.push_str(&format!(
                "{rejected} resident records could not be verified"
            ));
        }
        self.runtime.residents = residents;
    }
}
