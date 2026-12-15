use super::*;

#[test]
fn rejects_scan_drift() -> Result<(), Box<dyn std::error::Error>> {
    let request = crate::contract::CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/source_union.json"
    ))?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some("doris-4.1.3-rc02-7126cf65d96".into());
    target.time_zone = Some("+00:00".into());
    let query = crate::compile(&request)?;
    query.emit_doris(&target)?;
    for indices in [vec![0, 1, 1], vec![1, 0], vec![0], vec![0, 0]] {
        let mut changed = query.clone();
        changed.sources = crate::SourceBindings::Sql(
            indices
                .into_iter()
                .map(|index| query.sources.as_slice()[index].clone())
                .collect(),
        );
        assert!(
            changed
                .assess_backend(&target)
                .reasons
                .contains(&Reason::UnknownLineage)
        );
        assert!(changed.emit_doris(&target).is_err());
    }
    let mut changed = query;
    let crate::SourceBindings::Sql(sources) = &mut changed.sources else {
        return Err("expected SQL bindings".into());
    };
    sources[0].logical_name = "unrelated".into();
    assert!(changed.emit_doris(&target).is_err());
    Ok(())
}

#[test]
fn combines_paths_by_evidence_and_policy() {
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut target = BackendTarget::new(Engine::Doris, policy);
        let local = policy == Policy::AllowLocal;
        target.grain.insert(0, true);
        target.readable.insert(0, true);
        target.columns.insert((0, 0), true);
        let mut scan = Detail::new(Phase::Source, Operation::Scan(0));
        scan.sources.push((0, 0));
        scan.candidate = Some(Candidate::Native);
        scan.evidence = Evidence::Verified;
        let mut distinct = Detail::new(Phase::Aggregate, Operation::CountDistinct);
        distinct.candidate = Some(Candidate::Native);
        distinct.evidence = Evidence::Verified;
        let assess = |target: &BackendTarget, entry: &Detail, proof: Proof| {
            summarize(target, vec![scan.clone(), entry.clone()], proof)
        };
        let verified = Proof {
            combination: true,
            local: true,
        };
        assert_eq!(
            assess(&target, &distinct, verified).conclusion,
            Conclusion::Native
        );
        distinct.candidate = Some(Candidate::Rewrite);
        assert_eq!(
            assess(&target, &distinct, verified).conclusion,
            Conclusion::Rewrite
        );
        assert_eq!(
            assess(&target, &distinct, Proof::default()).conclusion,
            Conclusion::Unverified
        );
        distinct.evidence = Evidence::ProbeOnly;
        assert_eq!(
            assess(
                &target,
                &distinct,
                Proof {
                    combination: true,
                    local: false
                }
            )
            .conclusion,
            Conclusion::Unverified
        );
        distinct.candidate = Some(Candidate::Unsupported);
        distinct.reasons.insert(Reason::LossyOperation);
        assert_eq!(
            assess(&target, &distinct, verified).conclusion,
            if local {
                Conclusion::Local
            } else {
                Conclusion::Unsupported
            }
        );
        target.readable.clear();
        assert_eq!(
            assess(&target, &distinct, verified).conclusion,
            if local {
                Conclusion::Unverified
            } else {
                Conclusion::Unsupported
            }
        );
        target.readable.insert(0, false);
        assert_eq!(
            assess(&target, &distinct, verified).conclusion,
            Conclusion::Unsupported
        );
        target.columns.insert((0, 0), false);
        let mut unknown = Detail::new(Phase::Row, Operation::Unknown);
        doris::assess(&target, &mut unknown);
        let report = summarize(&target, vec![scan, distinct, unknown], verified);
        assert_eq!(report.conclusion, Conclusion::DataLoss);
        for reason in [
            Reason::UnknownOperator,
            Reason::DataLoss,
            Reason::LossyOperation,
        ] {
            assert!(report.reasons.contains(&reason));
        }
    }
}
