use hudr2::{models::HerdrPane, opencode::read_opencode_session};
use rusqlite::Connection;
use std::{fs, process::Command};

#[test]
fn refresh_observes_child_transitions_without_starting_opencode() {
    // Run the public reader in a separate process: never change the test runner's PATH.
    if std::env::var_os("HUDR2_LOCAL_READER_PROBE").is_none() {
        let tmp = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        fs::write(
            tmp.path().join("opencode.cmd"),
            "@echo hit>>launches\r\n@echo {\"data\":[]}\r\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = tmp.path().join("opencode");
            fs::write(
                &file,
                "#!/bin/sh\necho hit >> launches\necho '{\"data\":[]}'\n",
            )
            .unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "refresh_observes_child_transitions_without_starting_opencode",
                "--nocapture",
            ])
            .env("HUDR2_LOCAL_READER_PROBE", "1")
            .env("OPENCODE_DB_PATH", tmp.path().join("local.db"))
            .env("PATH", tmp.path())
            .current_dir(tmp.path())
            .status()
            .unwrap();
        assert!(
            !tmp.path().join("launches").exists(),
            "refresh launched OpenCode"
        );
        assert!(status.success());
        return;
    }
    let conn = Connection::open("local.db").unwrap();
    let panes = [HerdrPane {
        cwd: Some("D:/sample".into()),
        agent_session_id: Some("child".into()),
        focused: true,
        ..Default::default()
    }];
    for table in ["session", "session_v2"] {
        conn.execute_batch(&format!("CREATE TABLE {table}(id TEXT PRIMARY KEY,parent_id TEXT,directory TEXT,agent TEXT,model TEXT,time_created INTEGER,time_busy INTEGER,time_idle INTEGER);
            INSERT INTO {table} VALUES ('root',NULL,'D:/sample','root-agent',NULL,1,NULL,NULL),('child','root','D:/sample','worker','{{\"providerID\":\"cliproxy\",\"id\":\"zen/example\"}}',2,3,NULL);")).unwrap();
        for (sql, state, finish) in [
            ("", "working", None),
            (" SET time_idle=5", "idle", Some(5)),
            (" SET time_busy=7", "working", None),
        ] {
            if !sql.is_empty() {
                conn.execute(&format!("UPDATE {table}{sql} WHERE id='child'"), [])
                    .unwrap();
            }
            let session = read_opencode_session("D:/sample", &panes, &[], None, None);
            assert_eq!(session.session_id.as_deref(), Some("root"));
            assert_eq!(session.subagent_invocations.len(), 1);
            let child = &session.subagent_invocations[0];
            assert_eq!(
                (&*child.model, &*child.status, child.finished_at),
                ("cliproxy/zen/example", state, finish)
            );
        }
        conn.execute_batch(&format!(
            "ALTER TABLE {table} DROP COLUMN time_busy; ALTER TABLE {table} DROP COLUMN time_idle"
        ))
        .unwrap();
        let session = read_opencode_session("D:/sample", &panes, &[], None, None);
        assert_eq!(session.subagent_invocations[0].status, "unknown");
        assert!(session.subagent_invocations[0].finished_at.is_none());
        conn.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
}
