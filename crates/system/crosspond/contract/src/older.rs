//! The ops that carried proven rows before `Rows`, one per kind of row, each as the rows it says
//! and back: a network built before `Rows` still sends them, and is still answered in them.
use borsh::BorshDeserialize;
use program::{Error, wrong_state};

use crate::rows::{Place, Row, Rows};
use crate::{
    Acked, Asking, Carded, Cards, Header, LinkId, Op, Proven, ProvenAck, ProvenLow, StandingRow,
    StateProof, cards_key, carriage_key, closed_key, commitment_key, halos_key, low_key,
    meeting_key, reads_key, settled_key, spoken_key, taken_key,
};

fn row(key: Vec<u8>, value: Vec<u8>, proof: &StateProof) -> Row {
    Row {
        key,
        value,
        proof: proof.clone(),
    }
}

fn packet(proven: &Proven) -> Row {
    let Proven { packet, proof } = proven;
    let key = commitment_key(packet.source, packet.seq);
    row(key, abi::encode(packet), proof)
}

fn low_mark(peer: LinkId, low: Option<&ProvenLow>) -> Option<Row> {
    low.map(|ProvenLow { n, proof }| row(low_key(peer, *n), Vec::new(), proof))
}

fn standing(told: &StandingRow) -> Row {
    match told {
        StandingRow::Reads { level, proof } => row(reads_key(), abi::encode(level), proof),
        StandingRow::Meeting { meeting, proof } => row(meeting_key(), abi::encode(meeting), proof),
        StandingRow::Halos { halos, proof } => row(halos_key(), abi::encode(halos), proof),
    }
}

pub fn rows(op: &Op, peer: LinkId) -> Option<(LinkId, Rows)> {
    let (link, height, header, rows) = match op {
        Op::Rows { link, rows } => return Some((*link, rows.clone())),
        Op::DeliverProven {
            link,
            height,
            header,
            low,
            packets,
        } => {
            let packets = packets.iter().map(packet);
            let rows = packets.chain(low_mark(peer, low.as_ref())).collect();
            (link, height, header, rows)
        }
        Op::DeliverCarded {
            link,
            height,
            header,
            low,
            packets,
        } => {
            let packets = packets.iter().flat_map(|carded| {
                let sent = &carded.proven.packet;
                let cards = row(
                    cards_key(sent.source, sent.seq),
                    abi::encode(&carded.cards),
                    &carded.proof,
                );
                [packet(&carded.proven), cards]
            });
            let rows = packets.chain(low_mark(peer, low.as_ref())).collect();
            (link, height, header, rows)
        }
        Op::Acked { link, acked } => {
            let acks = acked.acks.iter().map(|ProvenAck { settled, proof }| {
                let key = settled_key(settled.destination, settled.seq);
                row(key, abi::encode(settled), proof)
            });
            (link, &acked.height, &acked.header, acks.collect())
        }
        Op::PeerReads {
            link,
            height,
            header,
            level,
            proof,
        } => {
            let reads = row(reads_key(), abi::encode(level), proof);
            (link, height, header, vec![reads])
        }
        Op::Heard {
            link,
            role,
            versions,
            height,
            header,
            proof,
        } => {
            let spoken = row(spoken_key(role), abi::encode(versions), proof);
            (link, height, header, vec![spoken])
        }
        Op::Meets {
            link,
            height,
            header,
            meeting,
            proof,
        } => {
            let meeting = row(meeting_key(), abi::encode(meeting), proof);
            (link, height, header, vec![meeting])
        }
        Op::Reported {
            link,
            height,
            header,
            taken,
            proof,
        } => {
            let taken = row(taken_key(peer), abi::encode(taken), proof);
            (link, height, header, vec![taken])
        }
        Op::Stands {
            link,
            height,
            header,
            rows,
        } => (link, height, header, rows.iter().map(standing).collect()),
        Op::Closed {
            link,
            height,
            header,
            proof,
        } => {
            let closed = row(closed_key(peer), Vec::new(), proof);
            (link, height, header, vec![closed])
        }
        _ => return None,
    };
    let rows = Rows {
        height: *height,
        header: header.clone(),
        rows,
    };
    Some((*link, rows))
}

pub fn asked(asking: &Asking) -> Rows {
    let Asking {
        request,
        carriage,
        height,
        header,
        proof,
    } = asking;
    Rows {
        height: *height,
        header: header.clone(),
        rows: vec![row(carriage_key(*request), abi::encode(carriage), proof)],
    }
}

pub fn asking(rows: &Rows) -> Result<Vec<Asking>, Error> {
    let mut asking = Vec::new();
    for Row { key, value, proof } in &rows.rows {
        let Some(place @ Place::Carriage { request }) = Place::of(key) else {
            continue;
        };
        asking.push(Asking {
            request,
            carriage: exact(&place, value)?,
            height: rows.height,
            header: rows.header.clone(),
            proof: proof.clone(),
        });
    }
    Ok(asking)
}

fn exact<T: BorshDeserialize>(place: &Place, value: &[u8]) -> Result<T, Error> {
    abi::decode(value).map_err(|_| unsaid(place))
}

fn unsaid(what: impl std::fmt::Display) -> Error {
    wrong_state(format!(
        "{what} has grown past what the other network's relay carries: it takes it once its crosspond is updated"
    ))
}

type Carried = (Proven, Option<(Cards, StateProof)>);

fn deliveries(
    link: LinkId,
    height: u64,
    header: &Option<Header>,
    mut low: Option<ProvenLow>,
    packets: &[Carried],
) -> Vec<Op> {
    let runs = packets.chunk_by(|one, next| one.1.is_some() == next.1.is_some());
    let deliver = |run: &[Carried]| {
        let low = low.take();
        let header = header.clone();
        let carded: Vec<Carded> = (run.iter())
            .filter_map(|(proven, cards)| {
                let (cards, proof) = cards.clone()?;
                Some(Carded {
                    proven: proven.clone(),
                    cards,
                    proof,
                })
            })
            .collect();
        if carded.is_empty() {
            return Op::DeliverProven {
                link,
                height,
                header,
                low,
                packets: run.iter().map(|(proven, _)| proven.clone()).collect(),
            };
        }
        Op::DeliverCarded {
            link,
            height,
            header,
            low,
            packets: carded,
        }
    };
    runs.map(deliver).collect()
}

pub fn ops(link: LinkId, rows: &Rows) -> Result<Vec<Op>, Error> {
    let Rows {
        height,
        header,
        rows,
    } = rows;
    let height = *height;
    let mut packets: Vec<Carried> = Vec::new();
    let mut low = None;
    let mut acks = Vec::new();
    let mut stands = Vec::new();
    let mut ops = Vec::new();
    for Row { key, value, proof } in rows {
        let place = Place::of(key).ok_or_else(|| unsaid("a row of a later kind"))?;
        let header = header.clone();
        let proof = proof.clone();
        match &place {
            Place::Packet { .. } => {
                let packet = exact(&place, value)?;
                packets.push((Proven { packet, proof }, None));
            }
            Place::Cards { seq, .. } => {
                let cards = exact(&place, value)?;
                let carried = packets
                    .iter_mut()
                    .find(|(proven, _)| proven.packet.seq == *seq);
                if let Some((_, beside)) = carried {
                    *beside = Some((cards, proof));
                }
            }
            Place::Low { n, .. } => low = Some(ProvenLow { n: *n, proof }),
            Place::Settled { .. } => {
                let settled = exact(&place, value)?;
                acks.push(ProvenAck { settled, proof });
            }
            Place::Reads => {
                let level = exact(&place, value)?;
                stands.push(StandingRow::Reads { level, proof });
            }
            Place::Meeting => {
                let meeting = exact(&place, value)?;
                stands.push(StandingRow::Meeting { meeting, proof });
            }
            Place::Halos => {
                let halos = exact(&place, value)?;
                stands.push(StandingRow::Halos { halos, proof });
            }
            Place::Closed { .. } => ops.push(Op::Closed {
                link,
                height,
                header,
                proof,
            }),
            Place::Taken { .. } => ops.push(Op::Reported {
                link,
                height,
                header,
                taken: exact(&place, value)?,
                proof,
            }),
            Place::Spoken { role } => ops.push(Op::Heard {
                link,
                role: role.clone(),
                versions: exact(&place, value)?,
                height,
                header,
                proof,
            }),
            Place::People { .. } => {}
            Place::Carriage { .. } => return Err(unsaid(&place)),
        }
    }
    if !stands.is_empty() {
        ops.push(Op::Stands {
            link,
            height,
            header: header.clone(),
            rows: stands,
        });
    }
    if !acks.is_empty() {
        let acked = Acked {
            height,
            header: header.clone(),
            acks,
        };
        ops.push(Op::Acked { link, acked });
    }
    ops.extend(deliveries(link, height, header, low, &packets));
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Coordinators, Packet, Relay, Settled, Taken};
    use identity_contract::{Being, HomeCard};

    const LINK: LinkId = 2;
    const PEER: LinkId = 5;

    fn proof(location: u64) -> StateProof {
        StateProof {
            location,
            proof: vec![7],
        }
    }

    fn proven(seq: u64) -> Proven {
        let packet = Packet {
            source: PEER,
            destination: LINK,
            seq,
            from: 18,
            name: "eddy".into(),
            via: None,
            port: "chat".into(),
            op: vec![1],
            sent: 9,
            deadline: None,
        };
        Proven {
            packet,
            proof: proof(seq),
        }
    }

    fn carded(seq: u64) -> Carded {
        let card = HomeCard {
            name: "eddy".into(),
            avatar: None,
            updated_at: 4,
            being: Being::Person,
        };
        Carded {
            proven: proven(seq),
            cards: vec![(18, card)],
            proof: proof(seq + 100),
        }
    }

    fn low() -> Option<ProvenLow> {
        Some(ProvenLow {
            n: 3,
            proof: proof(3),
        })
    }

    fn standing() -> Vec<StandingRow> {
        let halo = Relay {
            key: vec![4; 32],
            at: String::new(),
        };
        vec![
            StandingRow::Reads {
                level: 1,
                proof: proof(1),
            },
            StandingRow::Meeting {
                meeting: Coordinators::default(),
                proof: proof(2),
            },
            StandingRow::Halos {
                halos: vec![halo],
                proof: proof(3),
            },
        ]
    }

    fn older() -> Vec<Op> {
        let (link, height, header) = (LINK, 6, None);
        let settled = Settled {
            source: LINK,
            destination: PEER,
            seq: 4,
            packet: [3; 32],
            result: Ok(vec![2]),
        };
        let taken = Taken {
            next_in: 5,
            epoch: 0,
            validators: vec![vec![1; 32]],
            header: Some(2),
            low_out: 3,
            at: 2,
            reported: Some(1),
        };
        vec![
            Op::DeliverProven {
                link,
                height,
                header: header.clone(),
                low: low(),
                packets: vec![proven(1), proven(2)],
            },
            Op::DeliverCarded {
                link,
                height,
                header: header.clone(),
                low: None,
                packets: vec![carded(1), carded(2)],
            },
            Op::Acked {
                link,
                acked: Acked {
                    height,
                    header: header.clone(),
                    acks: vec![ProvenAck {
                        settled,
                        proof: proof(4),
                    }],
                },
            },
            Op::Stands {
                link,
                height,
                header: header.clone(),
                rows: standing(),
            },
            Op::Closed {
                link,
                height,
                header: header.clone(),
                proof: proof(1),
            },
            Op::Heard {
                link,
                role: "crosspond/release".into(),
                versions: vec![[3; 32]],
                height,
                header: header.clone(),
                proof: proof(1),
            },
            Op::Reported {
                link,
                height,
                header,
                taken,
                proof: proof(1),
            },
        ]
    }

    #[test]
    fn each_op_that_carried_rows_says_the_same_rows_there_and_back() {
        for op in older() {
            let (link, said) = rows(&op, PEER).expect("the op carries rows");
            assert_eq!(ops(link, &said).unwrap(), [op]);
        }
    }

    #[test]
    fn what_a_relay_before_stands_told_apart_is_said_back_in_one_stands() {
        let (link, height, header) = (LINK, 6, None);
        let apart = [
            Op::PeerReads {
                link,
                height,
                header: header.clone(),
                level: 1,
                proof: proof(1),
            },
            Op::Meets {
                link,
                height,
                header: header.clone(),
                meeting: Coordinators::default(),
                proof: proof(2),
            },
        ];
        let rows = Rows {
            height,
            header: header.clone(),
            rows: (apart.iter())
                .filter_map(|op| rows(op, PEER))
                .flat_map(|(_, said)| said.rows)
                .collect(),
        };
        let mut told = standing();
        told.truncate(apart.len());
        let stands = Op::Stands {
            link,
            height,
            header,
            rows: told,
        };
        assert_eq!(ops(LINK, &rows).unwrap(), [stands]);
    }

    #[test]
    fn packets_with_and_without_cards_go_in_the_ops_that_carry_each_in_their_order() {
        let mixed = [
            Op::DeliverProven {
                link: LINK,
                height: 6,
                header: None,
                low: low(),
                packets: vec![proven(1)],
            },
            Op::DeliverCarded {
                link: LINK,
                height: 6,
                header: None,
                low: None,
                packets: vec![carded(2)],
            },
        ];
        let rows = Rows {
            height: 6,
            header: None,
            rows: (mixed.iter())
                .filter_map(|op| rows(op, PEER))
                .flat_map(|(_, said)| said.rows)
                .collect(),
        };
        assert_eq!(ops(LINK, &rows).unwrap(), mixed);
    }

    #[test]
    fn a_row_that_has_grown_and_one_of_a_later_kind_are_both_refused() {
        let packet = &proven(1);
        let mut grown = super::packet(packet);
        grown.value.push(1);
        let later = row(b"tomorrow/".to_vec(), vec![1], &proof(1));
        let rows = |rows| Rows {
            height: 6,
            header: None,
            rows,
        };
        assert!(ops(LINK, &rows(vec![grown])).is_err());
        let beside = vec![super::packet(packet), later];
        assert!(ops(LINK, &rows(beside)).is_err());
    }

    #[test]
    fn a_packet_goes_to_an_older_end_without_the_cards_that_end_cannot_read() {
        let packet = &proven(1);
        let people = row(crate::people_key(PEER, 1), vec![0; 4], &proof(2));
        let rows = |rows| Rows {
            height: 6,
            header: None,
            rows,
        };
        let bare = ops(LINK, &rows(vec![super::packet(packet)])).unwrap();
        let beside = rows(vec![super::packet(packet), people]);
        assert_eq!(ops(LINK, &beside).unwrap(), bare);
        assert_eq!(bare.len(), 1);
    }
}
