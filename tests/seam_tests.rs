#[cfg(test)]
mod tests {
    use hudr2::models::{HerdrPane, TelemetrySnapshot};
    use hudr2::opencode::{extract_prefix, resolve_pool_account_prefixes};
    use hudr2::state::{AppState, ClickAction};
    use hudr2::tree::read_mcp_servers;
    use hudr2::ui;

    #[test]
    fn test_app_state_collapse_toggle() {
        let mut state = AppState::new();
        assert!(!state.collapsed_cards[0]);
        state.toggle_card(0);
        assert!(state.collapsed_cards[0]);
        state.toggle_card(0);
        assert!(!state.collapsed_cards[0]);
    }

    #[test]
    fn test_app_state_toggle_all() {
        let mut state = AppState::new();
        state.toggle_all_collapse();
        assert!(state.collapsed_cards.iter().all(|&c| c));
        state.toggle_all_collapse();
        assert!(state.collapsed_cards.iter().all(|&c| !c));
    }

    #[test]
    fn test_herdr_pane_model() {
        let pane = HerdrPane {
            pane_id: "w1:p1".to_string(),
            tab_id: Some("w1:t1".to_string()),
            workspace_id: Some("w1".to_string()),
            cwd: Some("D:/test".to_string()),
            terminal_title: Some("OC | Titulo".to_string()),
            terminal_title_stripped: Some("OC | Titulo".to_string()),
            focused: true,
            agent_status: Some("working".to_string()),
            agent: Some("opencode".to_string()),
            agent_session_id: Some("ses_123".to_string()),
            ..Default::default()
        };
        assert_eq!(pane.pane_id, "w1:p1");
        assert!(pane.focused);
        assert_eq!(pane.agent_session_id.as_deref(), Some("ses_123"));
    }

    #[test]
    fn test_mouse_click_open_pc_vs_collapse() {
        let mut state = AppState::new();
        // Estado (0): expandido, Contexto (1): expandido, Proyecto (2): expandido
        state.collapsed_cards[2] = false;

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        state.card_bounds = render_out.bounds;

        // La línea 0 es el banner
        assert!(render_out.lines[0].contains(":: HUDR2 ::"));
        assert!(!render_out.lines[0].contains("GENTLEMAN"));

        // Ubicar coordenadas antes de la llamada mutable
        let proj_start_line = state
            .card_bounds
            .iter()
            .find(|b| b.id == "proyecto")
            .unwrap()
            .start_line;
        let open_start_line = state
            .card_bounds
            .iter()
            .find(|b| b.id == "open_folder")
            .unwrap()
            .start_line;

        assert_eq!(open_start_line, proj_start_line + 1);

        // 1. Clic en el encabezado de Proyecto (start_line) debe colapsar Proyecto (idx 2)
        let click_header = state.handle_mouse_click(proj_start_line, 0);
        match click_header {
            Some(ClickAction::ToggledCard(2)) => {}
            other => panic!("Esperaba ToggledCard(2), obtuve {:?}", other.is_some()),
        }

        // Reabrir proyecto para probar clic en [abrir en PC ↗]
        state.collapsed_cards[2] = false;
        let render_out2 = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        state.card_bounds = render_out2.bounds;

        // 2. Clic en [abrir en PC ↗] (start_line + 1) debe disparar OpenFolder y NO colapsar Proyecto
        let click_open = state.handle_mouse_click(open_start_line, 0);
        match click_open {
            Some(ClickAction::OpenFolder(_)) => {}
            other => panic!("Esperaba OpenFolder, obtuve {:?}", other.is_some()),
        }
        // Proyecto debe seguir expandido
        assert!(!state.collapsed_cards[2]);
    }

    #[test]
    fn test_card_boundaries_no_off_by_one() {
        let mut state = AppState::new();
        // Expandir Estado, Contexto y Proyecto
        state.collapsed_cards[0] = false;
        state.collapsed_cards[1] = false;
        state.collapsed_cards[2] = false;

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        state.card_bounds = render_out.bounds;

        let estado_start = state
            .card_bounds
            .iter()
            .find(|b| b.id == "estado")
            .unwrap()
            .start_line;
        let estado_end = state
            .card_bounds
            .iter()
            .find(|b| b.id == "estado")
            .unwrap()
            .end_line;
        let ctx_start = state
            .card_bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap()
            .start_line;
        let ctx_end = state
            .card_bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap()
            .end_line;
        let proj_start = state
            .card_bounds
            .iter()
            .find(|b| b.id == "proyecto")
            .unwrap()
            .start_line;

        // Estado arranca exactamente en línea 1 (línea 0 es el banner)
        assert_eq!(estado_start, 1);
        // Contexto arranca en estado.end_line + 1
        assert_eq!(ctx_start, estado_end + 1);
        // Proyecto arranca en contexto.end_line + 1
        assert_eq!(proj_start, ctx_end + 1);

        // Clic en encabezado de Estado (línea 1) debe alternar Estado (idx 0)
        let res = state.handle_mouse_click(estado_start, 0);
        assert!(matches!(res, Some(ClickAction::ToggledCard(0))));

        // Clic en encabezado de Contexto debe alternar Contexto (idx 1)
        let res2 = state.handle_mouse_click(ctx_start, 0);
        assert!(matches!(res2, Some(ClickAction::ToggledCard(1))));
    }

    #[test]
    fn test_mcp_deduplication() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let opencode_json = dir.path().join("opencode.json");
        std::fs::write(
            &opencode_json,
            r#"{
                "mcp": {
                    "engram": { "type": "local", "enabled": true },
                    "servers": {
                        "engram": { "type": "local", "enabled": true },
                        "context7": { "type": "remote", "enabled": true }
                    }
                }
            }"#,
        )
        .unwrap();

        let mcps = read_mcp_servers(dir.path().to_str().unwrap());
        let engram_count = mcps.iter().filter(|m| m.name == "engram").count();
        assert_eq!(engram_count, 1, "Engram no debe estar duplicado");
    }

    #[test]
    fn test_mcp_disabled_field_is_read_as_off() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let opencode_json = dir.path().join("opencode.json");
        std::fs::write(
            &opencode_json,
            r#"{
                "mcp": {
                    "servers": {
                        "hudr2-fixture-off": { "type": "local", "disabled": true },
                        "hudr2-fixture-on": { "type": "remote" }
                    }
                }
            }"#,
        )
        .unwrap();

        let mcps = read_mcp_servers(dir.path().to_str().unwrap());
        let off = mcps
            .iter()
            .find(|m| m.name == "hudr2-fixture-off")
            .expect("el servidor con disabled:true debe listarse");
        let on = mcps
            .iter()
            .find(|m| m.name == "hudr2-fixture-on")
            .expect("el servidor sin campo de control debe listarse");

        assert!(!off.enabled, "disabled:true debe leerse como deshabilitado");
        assert!(on.enabled, "sin campo de control el servidor está activo");
        assert_eq!(off.shape, hudr2::models::McpConfigShape::Servers);
        assert_eq!(off.scope, hudr2::models::McpScope::Project);
        assert_eq!(off.source, opencode_json.display().to_string());
        assert!(off.toggleable(), "la forma V2 admite interruptor");
    }

    #[test]
    fn test_mcp_legacy_enabled_false_is_read_as_off() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let opencode_json = dir.path().join("opencode.json");
        std::fs::write(
            &opencode_json,
            r#"{"mcp":{"hudr2-legacy-off":{"type":"local","enabled":false}}}"#,
        )
        .unwrap();

        let mcps = read_mcp_servers(dir.path().to_str().unwrap());
        let legacy = mcps
            .iter()
            .find(|m| m.name == "hudr2-legacy-off")
            .expect("la forma V1 debe listarse");

        assert!(!legacy.enabled, "enabled:false debe leerse como deshabilitado");
        assert_eq!(legacy.shape, hudr2::models::McpConfigShape::Legacy);
    }

    #[test]
    fn test_mcp_card_reports_configured_and_off_not_online() {
        let mut state = AppState::new();
        state.snapshot.mcps = vec![
            hudr2::models::McpServer {
                name: "hudr2-render-on".to_string(),
                mcp_type: "local".to_string(),
                enabled: true,
                scope: hudr2::models::McpScope::Project,
                shape: hudr2::models::McpConfigShape::Servers,
                source: "opencode.json".to_string(),
            },
            hudr2::models::McpServer {
                name: "hudr2-render-off".to_string(),
                mcp_type: "remote".to_string(),
                enabled: false,
                scope: hudr2::models::McpScope::Global,
                shape: hudr2::models::McpConfigShape::Legacy,
                source: "global.json".to_string(),
            },
        ];

        let out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 60);
        let joined = out.lines.join("\n");

        assert!(
            joined.contains("2 configurados"),
            "la cabecera debe contar los configurados, no los conectados: {joined}"
        );
        assert!(
            joined.contains("1 deshabilitado"),
            "la cabecera debe informar cuántos están deshabilitados: {joined}"
        );
        assert!(
            joined.contains("hudr2-render-off"),
            "los deshabilitados deben seguir visibles"
        );
        assert!(!joined.contains("en línea"), "no debe afirmarse conexión");
        assert!(!joined.contains("activos"), "no debe decir «activos»");
        assert!(
            joined.contains("[apagar]") && joined.contains("[encender]"),
            "cada fila con control debe ofrecer su acción: {joined}"
        );
        assert!(
            joined.contains("[local\u{00b7}proj]") && joined.contains("[remote\u{00b7}global]"),
            "el alcance debe quedar visible en la fila"
        );
    }

    #[test]
    fn test_set_mcp_enabled_flips_legacy_enabled_without_reordering() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode.json");
        let original = r#"{"zeta":1,"mcp":{"hudr2-legacy-flag":{"type":"local","enabled":true},"alpha":2},"beta":3}"#;
        std::fs::write(&path, original).unwrap();

        let changed = hudr2::tree::set_mcp_enabled(
            &path.display().to_string(),
            "hudr2-legacy-flag",
            hudr2::models::McpConfigShape::Legacy,
            false,
        )
        .expect("la forma V1 debe poder deshabilitarse");

        assert!(changed);
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(
            after.contains(r#""enabled":false"#),
            "debe escribir enabled:false: {after}"
        );
        assert!(
            after.starts_with(r#"{"zeta":1,"mcp":"#),
            "el orden de las claves debe preservarse: {after}"
        );

        let again = hudr2::tree::set_mcp_enabled(
            &path.display().to_string(),
            "hudr2-legacy-flag",
            hudr2::models::McpConfigShape::Legacy,
            false,
        )
        .unwrap();
        assert!(!again, "repetir el mismo estado no debe reescribir");
    }

    #[test]
    fn test_set_mcp_enabled_inserts_disabled_for_servers_shape() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode.json");
        std::fs::write(
            &path,
            r#"{"mcp":{"servers":{"hudr2-insert":{"type":"local"}}}}"#,
        )
        .unwrap();

        hudr2::tree::set_mcp_enabled(
            &path.display().to_string(),
            "hudr2-insert",
            hudr2::models::McpConfigShape::Servers,
            false,
        )
        .expect("la forma V2 debe aceptar la inserción de disabled");

        let after = std::fs::read_to_string(&path).unwrap();
        assert!(
            after.contains("\"disabled\": true"),
            "debe insertar disabled junto al resto del objeto: {after}"
        );

        let mcps = read_mcp_servers(dir.path().to_str().unwrap());
        let entry = mcps
            .iter()
            .find(|m| m.name == "hudr2-insert")
            .expect("el servidor debe seguir leyéndose");
        assert!(!entry.enabled, "tras escribir, la lectura debe verlo off");
    }

    #[test]
    fn test_set_mcp_enabled_rejects_non_strict_json_and_agent_host() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode.json");
        // Coma final: JSON no estricto. Se niega a editarlo en vez de reescribir.
        let original = r#"{"mcp":{"hudr2-loose":{"type":"local","enabled":true},}}"#;
        std::fs::write(&path, original).unwrap();

        let err = hudr2::tree::set_mcp_enabled(
            &path.display().to_string(),
            "hudr2-loose",
            hudr2::models::McpConfigShape::Legacy,
            false,
        )
        .expect_err("el JSON no estricto debe rechazarse");
        assert!(err.contains("JSON"), "el error debe explicar el motivo: {err}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            original,
            "el archivo debe quedar intacto"
        );

        let agent_err = hudr2::tree::set_mcp_enabled(
            &path.display().to_string(),
            "hudr2-loose",
            hudr2::models::McpConfigShape::AgentHost,
            false,
        )
        .expect_err("los entornos de agente no tienen interruptor verificado");
        assert!(
            agent_err.contains("verificado"),
            "el error debe explicar la falta de interruptor: {agent_err}"
        );
    }

    #[test]
    fn test_mcp_row_click_requests_toggle_from_snapshot() {
        let mut state = AppState::new();
        state.snapshot.mcps = vec![hudr2::models::McpServer {
            name: "hudr2-click".to_string(),
            mcp_type: "local".to_string(),
            enabled: true,
            scope: hudr2::models::McpScope::Global,
            shape: hudr2::models::McpConfigShape::Servers,
            source: "C:/tmp/opencode.json".to_string(),
        }];
        state.collapsed_cards[10] = false;

        let render_out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            60,
        );
        state.card_bounds = render_out.bounds;

        let row = state
            .card_bounds
            .iter()
            .find(|b| b.action_type == Some("toggle_mcp"))
            .expect("cada fila con control debe declarar la acción toggle_mcp");

        let click = state.handle_mouse_click(row.start_line, 0);
        assert_eq!(
            click,
            Some(ClickAction::ToggleMcp {
                source: "C:/tmp/opencode.json".to_string(),
                name: "hudr2-click".to_string(),
                shape: hudr2::models::McpConfigShape::Servers,
                enable: false,
            }),
            "el clic debe pedir el estado contrario al actual"
        );
    }

    #[test]
    fn test_mcp_config_larger_than_one_mib_is_ignored() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let opencode_json = dir.path().join("opencode.json");
        let mut config = String::from(r#"{"mcp":{"oversized":{"type":"local","enabled":true}}}"#);
        config.push_str(&" ".repeat(1024 * 1024));
        std::fs::write(opencode_json, config).unwrap();
        let pi_dir = dir.path().join("pi-agent");
        std::fs::create_dir(&pi_dir).unwrap();
        std::fs::write(
            pi_dir.join("mcp.json"),
            r#"{"mcpServers":{"fallback":{"type":"remote","enabled":true}}}"#,
        )
        .unwrap();
        unsafe {
            std::env::set_var("PI_AGENT_DIR", &pi_dir);
        }

        let mcps = read_mcp_servers(dir.path().to_str().unwrap());
        unsafe {
            std::env::remove_var("PI_AGENT_DIR");
        }

        assert!(
            mcps.iter().all(|m| m.name != "oversized"),
            "Las configuraciones MCP mayores de 1 MiB deben ignorarse"
        );
        assert!(
            mcps.iter().any(|m| m.name == "fallback"),
            "Ignorar un archivo sobredimensionado no debe impedir procesar los demás candidatos"
        );
    }

    #[test]
    fn test_flash_notice_placement_in_integraciones_not_in_header() {
        let state = AppState::new();
        let flash_text = "+ Cuotas actualizadas";
        let render_out = ui::render_screen(
            &state.snapshot,
            &state.collapsed_cards,
            Some(flash_text),
            44,
        );

        // La línea 0 (header) NUNCA debe contener el flash notice
        assert!(!render_out.lines[0].contains("Cuotas actualizadas"));
        assert!(render_out.lines[0].contains(":: HUDR2 ::"));
        assert!(!render_out.lines[0].contains("GENTLEMAN"));

        // La línea 1 debe ser el inicio de Estado
        assert!(render_out.lines[1].contains("Estado"));

        // El flash notice debe estar dentro de la tarjeta de Integraciones
        let _int_bounds = state.card_bounds.iter().find(|b| b.id == "integraciones");
        // Verificar que alguna línea contenga el flash notice
        let found_notice = render_out
            .lines
            .iter()
            .any(|l| l.contains("Cuotas actualizadas"));
        assert!(
            found_notice,
            "El flash notice debe estar presente en la pantalla"
        );

        // Y debe estar después de proyecto
        let notice_idx = render_out
            .lines
            .iter()
            .position(|l| l.contains("Cuotas actualizadas"))
            .unwrap();
        let proj_idx = render_out
            .lines
            .iter()
            .position(|l| l.contains("Proyecto"))
            .unwrap();
        assert!(
            notice_idx > proj_idx,
            "El flash notice debe estar en integraciones (después de proyecto)"
        );
    }

    #[test]
    fn test_flash_notice_expiry() {
        let mut state = AppState::new();
        state.set_flash_notice(Some("Test aviso".to_string()), 10);
        assert_eq!(state.flash_notice.as_deref(), Some("Test aviso"));

        // Esperar que expire
        std::thread::sleep(std::time::Duration::from_millis(15));
        let expired = state.check_flash_notice_expiry();
        assert!(expired);
        assert!(state.flash_notice.is_none());
    }

    #[test]
    fn test_prefix_and_pool_extraction() {
        let known = vec![
            "agy2_1".to_string(),
            "agy2_2".to_string(),
            "agy3_1".to_string(),
            "agy3_2".to_string(),
            "agy_1".to_string(),
            "agy".to_string(),
        ];

        // 1. Extraer de agente sdd-orchestrator-agy2_1
        let pfx = extract_prefix("sdd-orchestrator-agy2_1", "gemini-3.8-flash-high", &known);
        assert_eq!(pfx.as_deref(), Some("agy2_1"));

        // 2. Extraer de modelo con pool
        let pool_prefixes = resolve_pool_account_prefixes("cliproxy/Pool-02-gemini", &known);
        assert!(
            pool_prefixes.contains(&"agy2_1".to_string())
                || pool_prefixes.contains(&"agy2_2".to_string())
        );

        // 3. Extraer de modelo directo
        let pfx_mod = extract_prefix(
            "sdd-orchestrator",
            "cliproxy/agy3_1/gemini-3.8-flash-high",
            &known,
        );
        assert_eq!(pfx_mod.as_deref(), Some("agy3_1"));
    }

    #[test]
    fn test_contexto_and_proyecto_click_separation() {
        let mut state = AppState::new();
        // Contexto (1) expandido, Proyecto (2) colapsado por defecto
        state.collapsed_cards[1] = false;
        state.collapsed_cards[2] = true;

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        state.card_bounds = render_out.bounds;

        let ctx_start = state
            .card_bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap()
            .start_line;
        let ctx_end = state
            .card_bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap()
            .end_line;
        let proj_start = state
            .card_bounds
            .iter()
            .find(|b| b.id == "proyecto")
            .unwrap()
            .start_line;

        // Proyecto inicia exactamente después del final de Contexto
        assert_eq!(proj_start, ctx_end + 1);

        // A. Clic en el borde inferior de Contexto (ctx_end) NO debe colapsar Contexto
        let click_ctx_bottom = state.handle_mouse_click(ctx_end, 0);
        assert!(
            click_ctx_bottom.is_none(),
            "El borde inferior de tarjeta abierta no debe colapsarla"
        );
        assert!(!state.collapsed_cards[1], "Contexto debe seguir expandido");

        // B. Clic en el encabezado de Proyecto (proj_start) debe expandir Proyecto
        let click_proj = state.handle_mouse_click(proj_start, 0);
        assert!(matches!(click_proj, Some(ClickAction::ToggledCard(2))));
        assert!(
            !state.collapsed_cards[2],
            "Proyecto ahora debe estar expandido"
        );
        assert!(
            !state.collapsed_cards[1],
            "Contexto debe seguir expandido sin colisión"
        );

        // Re-render con Proyecto expandido
        let render_out_expanded =
            ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        state.card_bounds = render_out_expanded.bounds;

        let open_line = state
            .card_bounds
            .iter()
            .find(|b| b.id == "open_folder")
            .unwrap()
            .start_line;
        let proj_start_expanded = state
            .card_bounds
            .iter()
            .find(|b| b.id == "proyecto")
            .unwrap()
            .start_line;
        assert_eq!(open_line, proj_start_expanded + 1);

        // C. Clic en [abrir en PC ↗] no colapsa Proyecto ni Contexto
        let click_open = state.handle_mouse_click(open_line, 0);
        assert!(matches!(click_open, Some(ClickAction::OpenFolder(_))));
        assert!(
            !state.collapsed_cards[2],
            "Proyecto no debe colapsar al abrir en PC"
        );
        assert!(
            !state.collapsed_cards[1],
            "Contexto no debe alterarse al abrir en PC"
        );

        // D. Clic en encabezado de Proyecto expandido colapsa Proyecto
        let click_proj_collapse = state.handle_mouse_click(proj_start_expanded, 0);
        assert!(matches!(
            click_proj_collapse,
            Some(ClickAction::ToggledCard(2))
        ));
        assert!(
            state.collapsed_cards[2],
            "Proyecto debe volver a colapsarse"
        );
        assert!(
            !state.collapsed_cards[1],
            "Contexto sigue expandido intacto"
        );

        // E. Clic en encabezado de Contexto colapsa Contexto
        let click_ctx_collapse = state.handle_mouse_click(ctx_start, 0);
        assert!(matches!(
            click_ctx_collapse,
            Some(ClickAction::ToggledCard(1))
        ));
        assert!(state.collapsed_cards[1], "Contexto debe colapsarse");
    }

    #[test]
    fn test_open_pc_button_not_truncated_in_narrow_width() {
        let mut state = AppState::new();
        state.collapsed_cards[2] = false; // Expandir proyecto
        state.snapshot.tree.root_path =
            "/path/to/some/very/long/project_directory_for_testing".to_string();

        // Probar en anchos estrechos típicos de un sidebar (36, 38, 40, 44, 48)
        for w in [36, 38, 40, 44, 48] {
            let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, w);
            let open_line = render_out
                .lines
                .iter()
                .find(|l| l.contains("abrir en PC"))
                .unwrap();

            // La frase "[abrir en PC ->]" NUNCA debe aparecer truncada como "[abrir en P"
            assert!(
                open_line.contains("[abrir en PC ->]"),
                "El botón debe estar completo en ancho {}: {}",
                w,
                open_line
            );
            assert!(
                !open_line.contains("[abrir en P "),
                "No debe estar cortado en ancho {}: {}",
                w,
                open_line
            );
        }
    }

    #[test]
    fn test_open_folder_function_does_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        hudr2::app::open_folder_in_explorer(dir.path().to_str().unwrap());
    }

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn test_paths_env_overrides() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let fake_opencode_db = tmp.path().join("opencode.db");
        std::fs::write(&fake_opencode_db, b"sqlite").unwrap();

        let fake_engram_db = tmp.path().join("engram.db");
        std::fs::write(&fake_engram_db, b"sqlite").unwrap();

        let fake_auths_dir = tmp.path().join("auths");
        std::fs::create_dir_all(&fake_auths_dir).unwrap();

        // Probar OPENCODE_DB_PATH
        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", fake_opencode_db.to_str().unwrap());
        }
        assert_eq!(hudr2::paths::resolve_opencode_db_path(), fake_opencode_db);
        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }

        // Probar ENGRAM_DB_PATH
        unsafe {
            std::env::set_var("ENGRAM_DB_PATH", fake_engram_db.to_str().unwrap());
        }
        assert_eq!(hudr2::paths::resolve_engram_db_path(), fake_engram_db);
        unsafe {
            std::env::remove_var("ENGRAM_DB_PATH");
        }

        // Probar CLIPROXY_AUTHS_DIR
        unsafe {
            std::env::set_var("CLIPROXY_AUTHS_DIR", fake_auths_dir.to_str().unwrap());
        }
        assert_eq!(hudr2::paths::resolve_auths_dir(), fake_auths_dir);
        unsafe {
            std::env::remove_var("CLIPROXY_AUTHS_DIR");
        }
    }

    #[test]
    fn test_paths_opencode_config_candidates_includes_project_and_user() {
        let tmp = tempfile::tempdir().unwrap();
        let target_str = tmp.path().to_str().unwrap();
        let candidates = hudr2::paths::opencode_config_candidates(target_str);

        assert!(!candidates.is_empty());
        assert!(candidates.iter().any(|c| c.ends_with("opencode.json")));
        assert!(candidates.iter().any(|c| c.starts_with(tmp.path())));
    }

    #[test]
    fn test_resolve_model_context_limit() {
        use hudr2::opencode::resolve_model_context_limit;

        // Gemini / Flash / Pro / Sonnet-4 / Opus-4 / DeepSeek -> 1_000_000
        assert_eq!(
            resolve_model_context_limit("gemini-3.8-flash-high"),
            1_000_000
        );
        assert_eq!(
            resolve_model_context_limit("cliproxy/gemini-2.5-pro"),
            1_000_000
        );
        assert_eq!(resolve_model_context_limit("google/flash-2.0"), 1_000_000);
        assert_eq!(resolve_model_context_limit("claude-sonnet-4"), 1_000_000);
        assert_eq!(resolve_model_context_limit("sonnet-4-20250501"), 1_000_000);
        assert_eq!(resolve_model_context_limit("claude-opus-4"), 1_000_000);
        assert_eq!(resolve_model_context_limit("opus-4"), 1_000_000);
        assert_eq!(resolve_model_context_limit("deepseek-coder-v2"), 1_000_000);
        assert_eq!(resolve_model_context_limit("deepseek-r1"), 1_000_000);

        // Claude-3-5 / Claude-3.5 / Haiku -> 200_000
        assert_eq!(
            resolve_model_context_limit("claude-3-5-sonnet-20241022"),
            200_000
        );
        assert_eq!(resolve_model_context_limit("claude-3.5-sonnet"), 200_000);
        assert_eq!(
            resolve_model_context_limit("claude-3-5-haiku-20241022"),
            200_000
        );
        assert_eq!(resolve_model_context_limit("claude-3.5-haiku"), 200_000);
        assert_eq!(
            resolve_model_context_limit("claude-3-haiku-20240307"),
            200_000
        );
        assert_eq!(resolve_model_context_limit("anthropic/haiku"), 200_000);

        // Qwen -> 128_000
        assert_eq!(resolve_model_context_limit("qwen-2.5-coder-32b"), 128_000);
        assert_eq!(resolve_model_context_limit("qwen-turbo"), 128_000);
        assert_eq!(resolve_model_context_limit("QWEN-2.5"), 128_000);

        // Default -> 1_000_000
        assert_eq!(resolve_model_context_limit("gpt-4o"), 1_000_000);
        assert_eq!(resolve_model_context_limit("custom-model"), 1_000_000);
        assert_eq!(resolve_model_context_limit(""), 1_000_000);
    }

    #[test]
    fn test_context_card_rendering_no_hardcoded_fallbacks() {
        let mut state = AppState::new();
        state.collapsed_cards[1] = false; // Contexto expandido
        state.snapshot.agent_session.active_turn_tokens = 0;
        state.snapshot.agent_session.tokens_input = 0;
        state.snapshot.agent_session.tokens_output = 0;
        state.snapshot.agent_session.context_limit = 1_000_000;

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        let ctx_bounds = render_out
            .bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap();
        let ctx_lines: Vec<&str> = render_out.lines[ctx_bounds.start_line..=ctx_bounds.end_line]
            .iter()
            .map(|s| s.as_str())
            .collect();

        // No debe contener los valores hardcodeados antiguos
        for line in &ctx_lines {
            let clean = ui::strip_ansi(line);
            assert!(!clean.contains("28.1k"), "No debe usar fallback 28_100");
            assert!(!clean.contains("64.6k"), "No debe usar fallback 64_600");
            assert!(!clean.contains("228"), "No debe usar fallback 228");
        }

        // Debe renderizar 0.0k
        let has_zero = ctx_lines.iter().any(|l| ui::strip_ansi(l).contains("0.0k"));
        assert!(has_zero, "Debe mostrar 0.0k para tokens cuando son 0");
    }

    #[test]
    fn test_context_card_dynamic_thresholds_and_notice() {
        let mut state = AppState::new();
        state.collapsed_cards[1] = false;
        state.snapshot.agent_session.context_limit = 100_000;

        // 1. < 50% -> Optimo, MINT, sin notice row
        state.snapshot.agent_session.active_turn_tokens = 40_000; // 40%
        let render_opt = ui::render_screen_with_diff_and_theme(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            44,
            &hudr2::theme::LINEAR_STUDIO,
        );
        let ctx_bounds = render_opt
            .bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap();
        let ctx_text: String =
            render_opt.lines[ctx_bounds.start_line..=ctx_bounds.end_line].join("\n");
        let ctx_clean = ui::strip_ansi(&ctx_text);

        assert!(
            ctx_clean.contains("● Optimo 40.0%"),
            "Debe mostrar Optimo 40.0%"
        );
        assert!(
            !ctx_clean.contains("[aviso]"),
            "Optimo < 50% no debe mostrar aviso"
        );
        assert!(
            ctx_text.contains(hudr2::config::MINT),
            "Optimo debe usar color MINT"
        );

        // 2. >= 50% y < 80% -> Maduro, AMBER, con notice row
        state.snapshot.agent_session.active_turn_tokens = 60_000; // 60%
        let render_mad = ui::render_screen_with_diff_and_theme(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            60,
            &hudr2::theme::LINEAR_STUDIO,
        );
        let ctx_bounds = render_mad
            .bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap();
        let ctx_text_mad: String =
            render_mad.lines[ctx_bounds.start_line..=ctx_bounds.end_line].join("\n");
        let ctx_clean_mad = ui::strip_ansi(&ctx_text_mad);

        assert!(
            ctx_clean_mad.contains("● Maduro 60.0% [/snew]"),
            "Debe mostrar Maduro 60.0% [/snew]"
        );
        assert!(
            ctx_clean_mad.contains("[aviso] Sesion madura: usa /snew para handover limpio"),
            "Maduro debe mostrar aviso"
        );
        assert!(
            ctx_text_mad.contains(hudr2::config::AMBER),
            "Maduro debe usar color AMBER"
        );

        // 3. >= 80% -> Saturado, CORAL, con notice row
        state.snapshot.agent_session.active_turn_tokens = 85_000; // 85%
        let render_sat = ui::render_screen_with_diff_and_theme(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            60,
            &hudr2::theme::LINEAR_STUDIO,
        );
        let ctx_bounds = render_sat
            .bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap();
        let ctx_text_sat: String =
            render_sat.lines[ctx_bounds.start_line..=ctx_bounds.end_line].join("\n");
        let ctx_clean_sat = ui::strip_ansi(&ctx_text_sat);

        assert!(
            ctx_clean_sat.contains("● Saturado 85.0% [/snew]"),
            "Debe mostrar Saturado 85.0% [/snew]"
        );
        assert!(
            ctx_clean_sat.contains("[aviso] Sesion madura: usa /snew para handover limpio"),
            "Saturado debe mostrar aviso"
        );
        assert!(
            ctx_text_sat.contains(hudr2::config::CORAL),
            "Saturado debe usar color CORAL"
        );
    }

    #[test]
    fn test_opencode_db_telemetry_scanning() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::HerdrPane;
        use hudr2::opencode::{read_opencode_session, resolve_session_for_pane};
        use rusqlite::Connection;

        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = Connection::open(&db_path).unwrap();

        conn.execute_batch(
            "CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY,
                agent TEXT,
                model TEXT,
                directory TEXT,
                title TEXT,
                time_updated INTEGER,
                time_archived INTEGER,
                tokens_input INTEGER,
                tokens_output INTEGER,
                cost REAL
            );
            CREATE TABLE session_message (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                type TEXT,
                time_created INTEGER,
                data TEXT
            );",
        )
        .unwrap();

        // 1. Sesión activa con tokens y costo en session_v2
        conn.execute(
            "INSERT INTO session_v2 (id, agent, model, directory, title, time_updated, time_archived, tokens_input, tokens_output, cost)
             VALUES ('ses_active', 'sdd-orchestrator', 'gemini-3.8-flash-high', 'D:/myproj', 'test session', 2000, NULL, 50000, 1500, 0.042)",
            [],
        ).unwrap();

        // 2. Sesión archivada en el mismo directorio (debe ignorarse por time_archived IS NOT NULL)
        conn.execute(
            "INSERT INTO session_v2 (id, agent, model, directory, title, time_updated, time_archived, tokens_input, tokens_output, cost)
             VALUES ('ses_archived', 'sdd-orchestrator', 'claude-3.5-sonnet', 'D:/myproj', 'old session', 3000, 3100, 1000, 200, 0.01)",
            [],
        ).unwrap();

        // Mensaje del asistente con tokens que incluyen cache.read y razonamiento
        let msg_data = r#"{
            "tokens": {
                "input": 2000,
                "output": 300,
                "reasoning": 50,
                "cache": {
                    "read": 40000,
                    "write": 100
                }
            },
            "content": [
                {
                    "type": "tool",
                    "name": "read",
                    "state": { "status": "completed", "input": { "path": "src/lib.rs" } }
                },
                {
                    "type": "tool",
                    "name": "edit",
                    "state": { "status": "completed", "input": { "path": "src/main.rs" } }
                },
                {
                    "type": "tool",
                    "name": "shell",
                    "state": { "status": "completed", "input": { "command": "cargo check" } }
                },
                {
                    "type": "tool",
                    "name": "mem_save",
                    "state": { "status": "completed" }
                }
            ]
        }"#;

        conn.execute(
            "INSERT INTO session_message (id, session_id, type, time_created, data)
             VALUES ('msg_1', 'ses_active', 'assistant', 2000, ?)",
            [msg_data],
        )
        .unwrap();

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }

        let pane = HerdrPane {
            pane_id: "p1".to_string(),
            tab_id: Some("t1".to_string()),
            workspace_id: None,
            cwd: Some("D:/myproj".to_string()),
            terminal_title: Some("test session".to_string()),
            terminal_title_stripped: Some("test session".to_string()),
            focused: true,
            agent_status: Some("working".to_string()),
            agent: Some("opencode".to_string()),
            agent_session_id: None,
            ..Default::default()
        };

        // Debe resolver ses_active y NO ses_archived
        let resolved = resolve_session_for_pane(&conn, &pane);
        assert!(resolved.is_some());
        assert_eq!(resolved.as_ref().unwrap().id, "ses_active");
        assert_eq!(resolved.as_ref().unwrap().tokens_input, Some(50000));
        assert_eq!(resolved.as_ref().unwrap().tokens_output, Some(1500));
        assert_eq!(resolved.as_ref().unwrap().cost, Some(0.042));

        let panes = vec![pane];
        let session = read_opencode_session("D:/myproj", &panes, &[], None, None);

        // Validar tokens desde session_v2
        assert_eq!(session.tokens_input, 50000);
        assert_eq!(session.tokens_output, 1500);
        assert_eq!(session.cost, 0.042);

        // Validar active turn tokens: 2000 + 300 + 50 + 40000 + 100 = 42450
        assert_eq!(session.active_turn_tokens, 42450);

        // Validar tool counts
        assert_eq!(session.tool_total, 4);
        assert_eq!(session.tool_reads, 1);
        assert_eq!(session.tool_writes, 1);
        assert_eq!(session.tool_bash, 1);
        assert_eq!(session.tool_engram, 1);

        // Validar attributed changes files_count (src/main.rs de edit)
        assert_eq!(session.attributed_changes.files_count, 1);

        // Validar caché por time_updated: si borramos los mensajes pero time_updated no cambió,
        // collect_message_stats debe devolver las estadísticas cacheadas intactas.
        conn.execute("DELETE FROM session_message", []).unwrap();
        let session2 = read_opencode_session("D:/myproj", &panes, &[], None, None);
        assert_eq!(
            session2.active_turn_tokens, 42450,
            "Caché preservó active_turn_tokens"
        );
        assert_eq!(session2.tool_total, 4, "Caché preservó tool_total");

        // Al limpiar caché y no haber mensajes, se recalculan desde SQLite vacío
        hudr2::opencode::clear_message_stats_cache();
        let session3 = read_opencode_session("D:/myproj", &panes, &[], None, None);
        assert_eq!(
            session3.tool_total, 0,
            "Al limpiar caché y no haber mensajes, total es 0"
        );

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
    }

    #[test]
    fn test_force_refresh_updates_both_context_and_quotas() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::app::force_refresh;
        use std::sync::Arc;
        use tokio::sync::RwLock;

        let tmp = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("CLIPROXY_AUTHS_DIR", tmp.path());
        }

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let app_state = Arc::new(RwLock::new(AppState::new()));

            // Ejecutar force_refresh interactivo sin golpear credenciales reales del host
            force_refresh(&app_state, true, true).await;

            let state = app_state.read().await;
            // El flash notice debe reflejar que actualizó cuotas y contexto
            assert!(state.flash_notice.is_some());
            let notice = state.flash_notice.as_ref().unwrap();
            assert!(notice.contains("contexto") || notice.contains("Contexto"));
        });

        unsafe {
            std::env::remove_var("CLIPROXY_AUTHS_DIR");
        }
    }

    #[test]
    fn test_pane_priority_focused_and_working_over_current_cwd() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::HerdrPane;
        use hudr2::opencode::read_opencode_session;
        use rusqlite::Connection;

        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = Connection::open(&db_path).unwrap();

        conn.execute_batch(
            "CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY,
                agent TEXT,
                model TEXT,
                directory TEXT,
                title TEXT,
                time_updated INTEGER,
                time_archived INTEGER,
                tokens_input INTEGER,
                tokens_output INTEGER,
                cost REAL
            );
            CREATE TABLE session_message (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                type TEXT,
                time_created INTEGER,
                data TEXT
            );",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO session_v2 (id, agent, model, directory, title, time_updated, time_archived, tokens_input, tokens_output, cost)
             VALUES ('ses_cwd', 'agent_cwd', 'gemini-3.8-flash-high', 'D:/workdir', 'title cwd', 1000, NULL, 100, 10, 0.01)",
            [],
        ).unwrap();

        conn.execute(
            "INSERT INTO session_v2 (id, agent, model, directory, title, time_updated, time_archived, tokens_input, tokens_output, cost)
             VALUES ('ses_focused', 'agent_focused', 'gemini-3.8-flash-high', 'D:/workdir', 'title focused', 2000, NULL, 200, 20, 0.02)",
            [],
        ).unwrap();

        conn.execute(
            "INSERT INTO session_v2 (id, agent, model, directory, title, time_updated, time_archived, tokens_input, tokens_output, cost)
             VALUES ('ses_working', 'agent_working', 'gemini-3.8-flash-high', 'D:/workdir', 'title working', 3000, NULL, 300, 30, 0.03)",
            [],
        ).unwrap();

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }

        let pane_cwd = HerdrPane {
            pane_id: "p_cwd".to_string(),
            tab_id: Some("t_other".to_string()),
            workspace_id: None,
            cwd: Some("D:/workdir".to_string()),
            terminal_title: Some("title cwd".to_string()),
            terminal_title_stripped: Some("title cwd".to_string()),
            focused: false,
            agent_status: Some("idle".to_string()),
            agent: Some("opencode".to_string()),
            agent_session_id: Some("ses_cwd".to_string()),
            ..Default::default()
        };

        let pane_focused = HerdrPane {
            pane_id: "p_focused".to_string(),
            tab_id: Some("t_other".to_string()),
            workspace_id: None,
            cwd: Some("D:/workdir".to_string()),
            terminal_title: Some("title focused".to_string()),
            terminal_title_stripped: Some("title focused".to_string()),
            focused: true,
            agent_status: Some("idle".to_string()),
            agent: Some("opencode".to_string()),
            agent_session_id: Some("ses_focused".to_string()),
            ..Default::default()
        };

        let pane_working = HerdrPane {
            pane_id: "p_working".to_string(),
            tab_id: Some("t_other".to_string()),
            workspace_id: None,
            cwd: Some("D:/workdir".to_string()),
            terminal_title: Some("title working".to_string()),
            terminal_title_stripped: Some("title working".to_string()),
            focused: false,
            agent_status: Some("working".to_string()),
            agent: Some("opencode".to_string()),
            agent_session_id: Some("ses_working".to_string()),
            ..Default::default()
        };

        // 1. focused_pane debe tener prioridad sobre generic current_cwd_pane
        let panes1 = vec![pane_cwd.clone(), pane_focused.clone()];
        let s1 = read_opencode_session("D:/workdir", &panes1, &[], None, None);
        assert_eq!(
            s1.agent, "agent_focused",
            "focused_pane debe ganar sobre generic current_cwd_pane"
        );

        // 2. working_pane debe tener prioridad sobre generic current_cwd_pane
        let panes2 = vec![pane_cwd.clone(), pane_working.clone()];
        let s2 = read_opencode_session("D:/workdir", &panes2, &[], None, None);
        assert_eq!(
            s2.agent, "agent_working",
            "working_pane debe ganar sobre generic current_cwd_pane"
        );

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
    }

    #[test]
    fn test_cuota_de_modelos_scoped_to_workspace_local_prefix() {
        let mut state = AppState::new();
        state.collapsed_cards[4] = false;

        state.snapshot.accounts = vec![
            hudr2::models::AccountQuota {
                prefix: "agy1".to_string(),
                auth_file: "auth1.json".to_string(),
                rem_5h: 90,
                rem_wk: 80,
                reset_5h: "2h".to_string(),
                reset_wk: "3d".to_string(),
                is_warning: false,
                is_critical: false,
                has_error: false,
                error_msg: String::new(),
                pools: vec![hudr2::models::QuotaPool {
                    label: "Claude-3.5".to_string(),
                    percent: 90,
                    pace: "normal".to_string(),
                    reset: "2h".to_string(),
                }],
            },
            hudr2::models::AccountQuota {
                prefix: "agy2".to_string(),
                auth_file: "auth2.json".to_string(),
                rem_5h: 50,
                rem_wk: 60,
                reset_5h: "4h".to_string(),
                reset_wk: "5d".to_string(),
                is_warning: false,
                is_critical: false,
                has_error: false,
                error_msg: String::new(),
                pools: vec![hudr2::models::QuotaPool {
                    label: "GPT-4o".to_string(),
                    percent: 50,
                    pace: "fast".to_string(),
                    reset: "4h".to_string(),
                }],
            },
        ];

        // Simulamos que globalmente en Herdr existen agy1 y agy2 activos,
        // pero en este espacio específico el local_prefix es agy1
        state.snapshot.agent_session.local_prefix = Some("agy1".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("agy1".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("agy2".to_string());

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let pools_bound = render_out.bounds.iter().find(|b| b.id == "pools").unwrap();
        let pools_text: String =
            render_out.lines[pools_bound.start_line..=pools_bound.end_line].join("\n");
        let pools_clean = ui::strip_ansi(&pools_text);

        // Debe ser Cuota de Modelos específico de agy1
        assert!(pools_clean.contains("Cuota de Modelos · agy1 *"));
        assert!(
            !pools_clean.contains("Multi-cuenta"),
            "No debe mostrar Multi-cuenta aunque all_active_prefixes tenga varias"
        );
        assert!(
            pools_clean.contains("Claude-3.5"),
            "Debe mostrar el pool de agy1"
        );
        assert!(
            !pools_clean.contains("GPT-4o"),
            "No debe mostrar el pool de agy2"
        );
    }

    #[test]
    fn test_gemini_is_sovereign_for_quota_health_and_critical_alerts() {
        use hudr2::models::AccountQuota;
        use hudr2::quotas::apply_quota_data;

        let mut acc = AccountQuota {
            prefix: "agy2_1".to_string(),
            auth_file: "dummy.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 59m".to_string(),
            rem_wk: 100,
            reset_wk: "4d 23h".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![],
        };

        // Simulamos un payload donde Claude está al 0% restante (consumo 100%, crítico si contara),
        // pero Gemini está saludable (88% restante en 5h y 95% semanal).
        let payload = serde_json::json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        {
                            "window": "5h",
                            "remainingFraction": 0.88,
                            "resetTime": "2026-11-05T18:00:00Z"
                        },
                        {
                            "window": "weekly",
                            "remainingFraction": 0.95,
                            "resetTime": "2026-11-10T12:00:00Z"
                        }
                    ]
                },
                {
                    "displayName": "Claude Models",
                    "buckets": [
                        {
                            "window": "5h",
                            "remainingFraction": 0.0,
                            "resetTime": "2026-11-05T18:00:00Z"
                        },
                        {
                            "window": "weekly",
                            "remainingFraction": 0.05,
                            "resetTime": "2026-11-12T12:00:00Z"
                        }
                    ]
                }
            ]
        });

        apply_quota_data(&mut acc, &payload);

        // Verificamos que Gemini manda sobre la salud:
        assert_eq!(acc.rem_5h, 88);
        assert_eq!(acc.rem_wk, 95);
        assert!(
            !acc.is_critical,
            "No debe ser crítico si Gemini tiene cuota suficiente, aunque Claude esté en 0%"
        );
        assert!(
            !acc.is_warning,
            "No debe estar en warning si Gemini está por encima del 70% restante"
        );

        // Sin embargo, los pools de Claude deben registrarse correctamente para inspección en la card de desglose
        let claude_5h = acc.pools.iter().find(|p| p.label == "Claude 5h").unwrap();
        assert_eq!(claude_5h.percent, 0);

        // Ahora comprobamos que si Gemini realmente se agota (ej. 10% restante en 5h => 90% usado >= 85),
        // sí se marca como crítico
        let critical_payload = serde_json::json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        {
                            "window": "5h",
                            "remainingFraction": 0.10,
                            "resetTime": "2026-11-05T18:00:00Z"
                        },
                        {
                            "window": "weekly",
                            "remainingFraction": 0.95,
                            "resetTime": "2026-11-10T12:00:00Z"
                        }
                    ]
                }
            ]
        });

        apply_quota_data(&mut acc, &critical_payload);
        assert_eq!(acc.rem_5h, 10);
        assert!(
            acc.is_critical,
            "Debe ser crítico cuando Gemini baja del 15% restante"
        );
    }

    #[test]
    fn test_ui_integraciones_card_reflects_gemini_sovereignty_without_false_criticals() {
        use hudr2::models::AccountQuota;
        use hudr2::quotas::apply_quota_data;
        use hudr2::state::AppState;

        let mut state = AppState::new();

        // Creamos una cuenta agy2_1 exactamente como en la captura del usuario:
        // Gemini al 98% restante, Claude al 9% restante (gastado)
        let mut acc = AccountQuota {
            prefix: "agy2_1".to_string(),
            auth_file: "auth.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 4m".to_string(),
            rem_wk: 100,
            reset_wk: "2d 12h".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![],
        };

        let quota_payload = serde_json::json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        {
                            "window": "5h",
                            "remainingFraction": 0.98,
                            "resetTime": "2026-11-05T18:00:00Z"
                        },
                        {
                            "window": "weekly",
                            "remainingFraction": 0.88,
                            "resetTime": "2026-11-10T12:00:00Z"
                        }
                    ]
                },
                {
                    "displayName": "Claude Models",
                    "buckets": [
                        {
                            "window": "5h",
                            "remainingFraction": 0.09,
                            "resetTime": "2026-11-05T18:00:00Z"
                        },
                        {
                            "window": "weekly",
                            "remainingFraction": 0.50,
                            "resetTime": "2026-11-12T12:00:00Z"
                        }
                    ]
                }
            ]
        });

        apply_quota_data(&mut acc, &quota_payload);

        state.snapshot.accounts.push(acc);
        state.snapshot.agent_session.local_prefix = Some("agy2_1".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("agy2_1".to_string());

        let render_out = ui::render_screen_with_diff_and_theme(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            50,
            &hudr2::theme::LINEAR_STUDIO,
        );
        let screen_text = ui::strip_ansi(&render_out.lines.join("\n"));

        // 1. La tarjeta NO debe marcar 'crític' en el encabezado
        assert!(
            screen_text.contains("Integraciones · 1 cuentas"),
            "El título debe mostrar 1 cuentas saludable, NO '! 1 crític'. Texto real:\n{}",
            screen_text
        );

        // 2. La línea de la cuenta NO debe decir [AGOTÁNDOSE]
        assert!(
            !screen_text.contains("[AGOTÁNDOSE]"),
            "No debe mostrar [AGOTÁNDOSE] porque Gemini está al 98%"
        );

        // 3. No debe haber banner de pánico ni acción de migración forzada para agy2_1
        assert!(
            !screen_text.contains("! CRÍTICO: agy2_1 (activa)"),
            "No debe alertar de migración crítica para agy2_1"
        );
        assert!(
            !screen_text.contains("x: migrar"),
            "No debe haber atajo de migración crítica en el footer"
        );

        // 4. En Cuota de Modelos: Claude 5h (0%) debe usar CORAL (rojo),
        // Gemini (98%) debe usar MINT (verde), y Claude Wk (50%) AMBER (amarillo)
        let pools_bound = render_out.bounds.iter().find(|b| b.id == "pools").unwrap();
        let pools_raw: String =
            render_out.lines[pools_bound.start_line..=pools_bound.end_line].join("\n");

        // Verificamos que contenga secuencias ANSI con CORAL (\x1b[38;2;248;113;113m) para Claude 5h
        assert!(
            pools_raw.contains(hudr2::config::CORAL),
            "Cuota de Modelos debe incluir color CORAL (rojo) para cuotas agotadas <=15%"
        );
        assert!(
            pools_raw.contains(hudr2::config::AMBER),
            "Cuota de Modelos debe incluir color AMBER (amarillo) para cuotas <=50%"
        );
        assert!(
            pools_raw.contains(hudr2::config::MINT),
            "Cuota de Modelos debe incluir color MINT (verde) para cuotas saludables"
        );
    }

    #[test]
    fn test_needs_redraw_lifecycle() {
        let mut state = AppState::new();
        assert!(
            state.needs_redraw,
            "AppState nuevo debe nacer con needs_redraw = true"
        );

        state.needs_redraw = false;
        state.set_flash_notice(Some("Aviso".to_string()), 5000);
        assert!(
            state.needs_redraw,
            "set_flash_notice debe marcar needs_redraw = true"
        );

        state.needs_redraw = false;
        state.toggle_card(1);
        assert!(
            state.needs_redraw,
            "toggle_card debe marcar needs_redraw = true"
        );

        state.needs_redraw = false;
        state.toggle_all_collapse();
        assert!(
            state.needs_redraw,
            "toggle_all_collapse debe marcar needs_redraw = true"
        );

        state.needs_redraw = false;
        state.scroll_down();
        assert!(
            state.needs_redraw,
            "scroll_down debe marcar needs_redraw = true"
        );

        state.needs_redraw = false;
        state.scroll_up();
        assert!(
            state.needs_redraw,
            "scroll_up debe marcar needs_redraw = true"
        );

        state.needs_redraw = false;
        state.toggle_all_collapse();
        assert!(
            state.needs_redraw,
            "toggle_all_collapse debe marcar needs_redraw = true"
        );

        // Expiración de aviso flash
        state.set_flash_notice(Some("Flash rápido".to_string()), 10);
        state.needs_redraw = false;
        std::thread::sleep(std::time::Duration::from_millis(15));
        let expired = state.check_flash_notice_expiry();
        assert!(expired);
        assert!(
            state.needs_redraw,
            "check_flash_notice_expiry al expirar debe marcar needs_redraw = true"
        );
    }

    #[test]
    fn test_git_telemetry_caching() {
        hudr2::git::clear_git_cache();
        let cur = std::env::current_dir().unwrap();
        let cur_str = cur.to_string_lossy().to_string();

        let t1 = hudr2::git::read_git_telemetry(&cur_str);
        assert!(t1.has_git, "El directorio de hudr2 es un repositorio git");

        let t2 = hudr2::git::read_git_telemetry(&cur_str);
        assert_eq!(t1.branch, t2.branch);
        assert_eq!(t1.modified, t2.modified);
        assert_eq!(t1.staged, t2.staged);

        hudr2::git::clear_git_cache();
    }

    #[test]
    fn test_engram_telemetry_caching() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        hudr2::engram::clear_engram_cache();

        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("engram.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        conn.execute_batch(
            "CREATE TABLE observations (
                id INTEGER PRIMARY KEY,
                project TEXT,
                deleted_at TEXT
            );
            CREATE TABLE sync_enrolled_projects (
                project TEXT PRIMARY KEY
            );
            INSERT INTO observations (id, project, deleted_at) VALUES (1, 'mytestproj', NULL);
            INSERT INTO observations (id, project, deleted_at) VALUES (2, 'mytestproj', NULL);",
        )
        .unwrap();
        drop(conn);

        unsafe {
            std::env::set_var("ENGRAM_DB_PATH", db_path.to_str().unwrap());
        }

        let proj_path = tmp.path().join("mytestproj");
        std::fs::create_dir_all(&proj_path).unwrap();
        let proj_str = proj_path.to_str().unwrap();

        let t1 = hudr2::engram::read_engram_telemetry(proj_str);
        assert!(t1.online);
        assert_eq!(t1.obs_count, 2);

        // Volver a leer: debe devolver la telemetría en caché
        let t2 = hudr2::engram::read_engram_telemetry(proj_str);
        assert_eq!(t2.obs_count, 2);

        hudr2::engram::clear_engram_cache();
        unsafe {
            std::env::remove_var("ENGRAM_DB_PATH");
        }
    }

    #[test]
    fn test_refresh_all_skips_tree_when_collapsed() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let app_state = std::sync::Arc::new(tokio::sync::RwLock::new(AppState::new()));
            let sentinel_tree = hudr2::models::ProjectTreeData {
                root_path: "sentinel_path".to_string(),
                total_dirs: 42,
                total_files: 99,
                tree: Vec::new(),
            };
            {
                let mut state = app_state.write().await;
                state.collapsed_cards[2] = true;
                state.snapshot.tree = sentinel_tree.clone();
            }

            hudr2::app::refresh_all(&app_state).await;

            {
                let state = app_state.read().await;
                assert_eq!(
                    state.snapshot.tree, sentinel_tree,
                    "Cuando la tarjeta de proyecto (idx 2) está colapsada, read_project_tree debe omitirse y mantener el árbol previo"
                );
                assert!(
                    state.needs_redraw,
                    "refresh_all debe marcar needs_redraw = true"
                );
            }
        });
    }

    #[test]
    fn test_refresh_all_preserves_in_flight_tool_update_progress() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let app_state = std::sync::Arc::new(tokio::sync::RwLock::new(AppState::new()));
            let progress = hudr2::models::ToolUpdateProgress {
                percent: 42,
                stage: "descargando".to_string(),
                spinner_idx: 3,
                elapsed_secs: 7,
            };
            {
                let mut state = app_state.write().await;
                state.collapsed_cards[2] = true;
                state.snapshot.ecosystem = hudr2::models::EcosystemTelemetry {
                    tools: vec![hudr2::models::ToolVersionInfo {
                        name: "pi".to_string(),
                        version: Some("v0.87.0".to_string()),
                        is_installed: true,
                        is_updating: true,
                        update_progress: Some(progress.clone()),
                        ..Default::default()
                    }],
                };
            }

            // A watcher/Herdr event triggers a full refresh while the update is running.
            hudr2::app::refresh_all(&app_state).await;

            let state = app_state.read().await;
            let pi = state
                .snapshot
                .ecosystem
                .tools
                .iter()
                .find(|t| t.name == "pi")
                .expect("refreshed ecosystem must still list pi");
            assert!(
                pi.is_updating,
                "refresh_all must not clear an in-flight update"
            );
            assert_eq!(pi.update_progress, Some(progress));

            let render = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 56);
            let text = render.lines.join("\n");
            assert!(
                text.contains("[\\ descargando 7s]"),
                "the progress monitor must stay visible after a refresh"
            );
            for tool in state
                .snapshot
                .ecosystem
                .tools
                .iter()
                .filter(|t| t.name != "pi")
            {
                assert!(!tool.is_updating && tool.update_progress.is_none());
            }
        });
    }

    #[tokio::test]
    async fn test_read_project_tree_prioritizes_directories_and_orders_alphabetically() {
        use hudr2::tree::read_project_tree;
        let tree_data = read_project_tree(".");
        assert!(!tree_data.tree.is_empty(), "El árbol no debe estar vacío");

        // Verificar que las carpetas aparezcan antes que los archivos en la raíz
        let mut seen_file = false;
        for node in &tree_data.tree {
            if node.is_dir {
                assert!(
                    !seen_file,
                    "Se encontró la carpeta '{}' después de un archivo; las carpetas deben ir primero",
                    node.name
                );
            } else {
                seen_file = true;
            }
        }
    }

    #[test]
    fn test_read_project_tree_keeps_globally_best_entries_at_capacity() {
        use hudr2::tree::read_project_tree;

        let tmp = tempfile::tempdir().unwrap();
        for name in ["z-dir", "a-dir", "m-dir"] {
            std::fs::create_dir(tmp.path().join(name)).unwrap();
        }
        for index in (0..2005).rev() {
            std::fs::write(tmp.path().join(format!("file-{index:04}.txt")), b"").unwrap();
        }

        let tree_data = read_project_tree(tmp.path().to_str().unwrap());
        let names: Vec<_> = tree_data
            .tree
            .iter()
            .map(|node| node.name.as_str())
            .collect();

        assert_eq!(names.len(), 2000);
        assert_eq!(&names[..3], ["a-dir", "m-dir", "z-dir"]);
        assert_eq!(names[3], "file-0000.txt");
        assert_eq!(names[1999], "file-1996.txt");
        assert!(!names.contains(&"file-1997.txt"));
    }

    #[test]
    fn test_normalize_model_str_strips_proxy_prefixes() {
        use hudr2::opencode::normalize_model_str;

        assert_eq!(
            normalize_model_str("cliproxy/agy3_1/gemini-3.8-flash-high"),
            "agy3_1/gemini-3.8-flash-high"
        );
        assert_eq!(
            normalize_model_str("opencode/pool-02-claude"),
            "pool-02-claude"
        );
        assert_eq!(
            normalize_model_str("cliproxy/opencode/gemini-2.5-pro"),
            "gemini-2.5-pro"
        );
        assert_eq!(
            normalize_model_str("direct-model-name"),
            "direct-model-name"
        );
    }

    #[test]
    fn test_quota_manager_and_collector_availability() {
        use hudr2::quotas::is_available;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("CLIPROXY_AUTHS_DIR", tmp.path().to_str().unwrap());
        }
        // En una carpeta vacía, is_available() debe ser false
        assert!(!is_available());

        // Con credencial JSON válida, is_available() debe ser true
        let auth_file = tmp.path().join("account.json");
        std::fs::write(
            &auth_file,
            r#"{"access_token": "token123", "email": "test@example.com"}"#,
        )
        .unwrap();
        assert!(is_available());

        unsafe {
            std::env::remove_var("CLIPROXY_AUTHS_DIR");
        }
    }

    #[test]
    fn test_ui_empty_accounts_renders_inactive_rows_gracefully() {
        let mut state = AppState::new();
        state.snapshot.accounts.clear();
        state.collapsed_cards[3] = false; // Integraciones expandida
        state.collapsed_cards[5] = false; // Cuota de Modelos expandida

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let screen_text = render_out.lines.join("\n");

        // Debe contener la fila inactiva en ambas tarjetas
        let inactive_matches: Vec<_> = render_out
            .lines
            .iter()
            .filter(|l| l.contains("Sin proveedor de cuotas activo") && l.contains("[inactivo]"))
            .collect();
        assert_eq!(
            inactive_matches.len(),
            2,
            "Tanto Integraciones como Cuota de Modelos deben mostrar la fila inactiva cuando accounts está vacío. Pantalla:\n{}",
            screen_text
        );
    }

    #[test]
    fn test_agent_session_generalization_renders_cleanly() {
        use hudr2::models::AgentSession;

        // 1. Verificar equivalencia de tipo y effective_model()
        let session = AgentSession {
            provider_name: "pi".to_string(),
            agent: "pi-coder".to_string(),
            model: "anthropic/claude-3-5-sonnet".to_string(),
            model_short: "claude-3.5-sonnet".to_string(),
            context_limit: 200_000,
            active_turn_tokens: 15_000,
            tokens_input: 45_000,
            tokens_output: 5_000,
            cost: 0.042,
            tool_reads: 8,
            tool_writes: 3,
            tool_bash: 2,
            tool_engram: 0,
            tool_total: 13,
            agent_status: "working".to_string(),
            ..Default::default()
        };

        let mut state = AppState::new();
        state.snapshot.agent_session = session;

        // Renderizar pantalla completa
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let screen_text = ui::strip_ansi(&render_out.lines.join("\n"));

        // El estado debe reflejar que el agente está trabajando y su modelo
        assert!(screen_text.contains(">> WORKING"));
        assert!(screen_text.contains("claude-3.5-sonnet"));
        assert!(screen_text.contains("Contexto"));
        assert!(screen_text.contains("Herramientas"));

        // Validar effective_model
        assert_eq!(
            state.snapshot.agent_session.effective_model(),
            "anthropic/claude-3-5-sonnet"
        );
        assert_eq!(state.snapshot.agent_session.provider_name, "pi");
        assert_eq!(state.snapshot.agent_session.tool_total, 13);
    }

    #[test]
    fn test_quota_error_handling_and_orphan_purge() {
        use hudr2::models::AccountQuota;
        use hudr2::quotas::{apply_quota_error, calculate_quota_pace, discover_accounts};

        let mut acc = AccountQuota::default();

        // 1. 401 -> expirado (acortado para no desbordar en terminales compactas)
        let err_401 = serde_json::json!({
            "error": { "code": 401, "status": "UNAUTHENTICATED", "message": "Token expired" }
        });
        apply_quota_error(&mut acc, 401, &err_401);
        assert!(acc.has_error);
        assert_eq!(acc.error_msg, "expirado");

        // 2. 403 TOS_VIOLATION -> tos suspendida
        let err_tos = serde_json::json!({
            "error": {
                "code": 403,
                "status": "PERMISSION_DENIED",
                "message": "This service has been disabled in this account for violation of Terms of Service.",
                "details": [{ "reason": "TOS_VIOLATION" }]
            }
        });
        apply_quota_error(&mut acc, 403, &err_tos);
        assert!(acc.has_error);
        assert_eq!(acc.error_msg, "tos suspendida");

        // 3. 429 -> rate limited
        let err_429 = serde_json::json!({
            "error": { "code": 429, "status": "RESOURCE_EXHAUSTED" }
        });
        apply_quota_error(&mut acc, 429, &err_429);
        assert!(acc.has_error);
        assert_eq!(acc.error_msg, "rate limited");

        // 4. Purga de cuentas huérfanas cuando un archivo .json se elimina
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("CLIPROXY_AUTHS_DIR", tmp.path().to_str().unwrap());
        }
        let f1 = tmp.path().join("antigravity-acc1.json");
        let f2 = tmp.path().join("antigravity-acc2.json");
        std::fs::write(&f1, r#"{"access_token":"t1","email":"a1@test.com"}"#).unwrap();
        std::fs::write(&f2, r#"{"access_token":"t2","email":"a2@test.com"}"#).unwrap();

        let mut list = Vec::new();
        discover_accounts(&mut list);
        assert_eq!(list.len(), 2);

        // Eliminar f2 y redescubrir: debe purgar acc2
        std::fs::remove_file(&f2).unwrap();
        discover_accounts(&mut list);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].prefix, "acc1");

        unsafe {
            std::env::remove_var("CLIPROXY_AUTHS_DIR");
        }

        // 5. Cálculo de pace sin fecha devuelve ~0%
        assert_eq!(calculate_quota_pace(90, false, None), "~0%");
    }

    #[test]
    fn test_ecosystem_card_rendering_and_click() {
        use hudr2::models::{EcosystemTelemetry, ToolVersionInfo};

        let mut state = AppState::new();
        state.snapshot.ecosystem = EcosystemTelemetry {
            tools: vec![
                ToolVersionInfo {
                    name: "pi".to_string(),
                    version: Some("v1.5.0".to_string()),
                    is_installed: true,
                    ..Default::default()
                },
                ToolVersionInfo {
                    name: "hudr2".to_string(),
                    version: Some("v0.1.0".to_string()),
                    is_installed: true,
                    ..Default::default()
                },
                ToolVersionInfo {
                    name: "gentle-ai".to_string(),
                    version: None,
                    is_installed: false,
                    ..Default::default()
                },
            ],
        };

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);
        state.card_bounds = render_out.bounds;

        let eco_bound = state
            .card_bounds
            .iter()
            .find(|b| b.id == "ecosystem")
            .expect("ecosystem card bound must exist");

        // El texto de la pantalla debe contener el título y herramientas
        let all_text = render_out.lines.join("\n");
        assert!(all_text.contains("Stack"));
        assert!(all_text.contains("Ecosistema"));
        assert!(all_text.contains("pi"));
        assert!(all_text.contains("v1.5.0"));
        assert!(all_text.contains("gentle-ai"));

        // Clic en la tarjeta de ecosistema alterna el colapso (idx 11)
        assert!(!state.collapsed_cards[11]);
        let res = state.handle_mouse_click(eco_bound.start_line, 0);
        assert!(matches!(res, Some(ClickAction::ToggledCard(11))));
        assert!(state.collapsed_cards[11]);
    }

    #[test]
    fn test_pi_jsonl_incremental_tail_and_context_cache() {
        use hudr2::pi::{clear_pi_tail_cache, read_pi_session_file};
        use std::io::Write;

        clear_pi_tail_cache();
        let tmp = tempfile::tempdir().unwrap();
        let agent_dir = tmp.path().join(".gentle-shell").join("agent");
        let ses_dir = agent_dir.join("sessions").join("test-proj");
        std::fs::create_dir_all(&ses_dir).unwrap();

        // 1. Configurar settings.json, cpamc-models-cache.json y models-store.json
        std::fs::write(
            agent_dir.join("settings.json"),
            r#"{"defaultProvider":"cpamc","defaultModel":"gpt-6.1-sol","defaultThinkingLevel":"high"}"#,
        )
        .unwrap();
        std::fs::write(
            agent_dir.join("cpamc-models-cache.json"),
            r#"[{"id":"gpt-6.1-sol","contextWindow":272000}]"#,
        )
        .unwrap();
        std::fs::write(
            agent_dir.join("models-store.json"),
            r#"{"cpamc":{"models":[{"id":"gpt-6.1-sol","contextWindow":370000}]}}"#,
        )
        .unwrap();

        let jsonl_path = ses_dir.join("2026_s1.jsonl");
        std::fs::write(&jsonl_path, "").unwrap();

        // Sesión vacía recién creada: debe hacer fallback a settings.json y preferir cpamc-models-cache.json (272k)
        let s0 = read_pi_session_file(&jsonl_path, &[], "working").unwrap();
        assert_eq!(s0.provider_name, "gentle-shell");
        assert_eq!(s0.model, "cpamc/gpt-6.1-sol");
        assert_eq!(s0.model_short, "gpt-6.1-sol");
        assert_eq!(s0.thinking_level.as_deref(), Some("high"));
        assert_eq!(s0.context_limit, 272_000);
        assert_eq!(s0.agent_status, "working");

        // 2. Append incremental de mensajes de asistente y toolResult de todo
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&jsonl_path)
            .unwrap();
        writeln!(
            f,
            r#"{{"type":"message","message":{{"role":"assistant","model":"gpt-6.1-sol","provider":"cpamc","usage":{{"input":1200,"output":300,"cacheRead":500,"totalTokens":2000,"cost":{{"total":0.015}}}},"content":[{{"type":"toolCall","name":"read"}},{{"type":"toolCall","name":"edit","arguments":{{"path":"src/main.rs"}}}},{{"type":"toolCall","name":"bash"}},{{"type":"toolCall","name":"mem_save"}}]}}}}"#
        )
        .unwrap();
        writeln!(
            f,
            r#"{{"type":"message","message":{{"role":"toolResult","toolName":"todo","details":{{"gentleTodo":{{"tasks":[{{"title":"Optimizar HUD","status":"in_progress"}},{{"title":"Tests","status":"done"}}]}}}}}}}}"#
        )
        .unwrap();
        f.flush().unwrap();

        let s1 = read_pi_session_file(&jsonl_path, &[], "idle").unwrap();
        assert_eq!(s1.tokens_input, 1200);
        assert_eq!(s1.tokens_output, 300);
        assert_eq!(s1.active_turn_tokens, 2000);
        assert!((s1.cost - 0.015).abs() < 1e-6);
        assert_eq!(s1.tool_total, 4);
        assert_eq!(s1.tool_reads, 1);
        assert_eq!(s1.tool_writes, 1);
        assert_eq!(s1.tool_bash, 1);
        assert_eq!(s1.tool_engram, 1);
        assert_eq!(s1.attributed_changes.files_count, 1);
        assert_eq!(s1.todos.len(), 2);
        assert_eq!(s1.todos[0].title, "Optimizar HUD");
        assert_eq!(s1.todos[0].status, "in_progress");

        // 3. Segundo turno append-only: solo lee los nuevos bytes y acumula tokens
        writeln!(
            f,
            r#"{{"type":"message","message":{{"role":"assistant","usage":{{"input":800,"output":200,"totalTokens":3100,"cost":{{"total":0.010}}}}}}}}"#
        )
        .unwrap();
        f.flush().unwrap();

        let s2 = read_pi_session_file(&jsonl_path, &[], "idle").unwrap();
        assert_eq!(s2.tokens_input, 2000);
        assert_eq!(s2.tokens_output, 500);
        assert_eq!(s2.active_turn_tokens, 3100);
        assert!((s2.cost - 0.025).abs() < 1e-6);

        clear_pi_tail_cache();
    }

    #[test]
    fn test_git_sensitive_file_protection_and_inline_diff_click() {
        use hudr2::git::{is_sensitive_file, read_file_diff_preview};
        use hudr2::models::GitFileChange;

        for secret in [
            ".env",
            ".env.local",
            "config/secrets.json",
            "keys/id_rsa",
            "cert.pem",
            "private.key",
            "oauth_token.txt",
            "auth-store.json",
        ] {
            assert!(
                is_sensitive_file(secret),
                "{secret} debe detectarse como sensible"
            );
            let preview = read_file_diff_preview(".", secret);
            assert_eq!(preview, vec!["[archivo sensible protegido - diff oculto]"]);
        }

        for safe in ["src/main.rs", "README.md", "Cargo.toml"] {
            assert!(
                !is_sensitive_file(safe),
                "{safe} no debe marcarse como sensible"
            );
        }

        // Probar clic en archivo dentro de la tarjeta Cambios (Git)
        let mut state = AppState::new();
        state.collapsed_cards[5] = false; // Cambios abierto
        state.snapshot.git.is_clean = false;
        state.snapshot.git.modified = 1;
        state.snapshot.git.files = vec![GitFileChange {
            path: ".env.secret".to_string(),
            status_code: "M".to_string(),
            added: 2,
            deleted: 1,
        }];

        let render_out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            state.selected_diff_file.as_deref(),
            &state.selected_diff_lines,
            &state.hidden_cards,
            48,
        );
        state.card_bounds = render_out.bounds;

        let file_bound = state
            .card_bounds
            .iter()
            .find(|b| b.action_type == Some("git_file_diff"))
            .expect("debe existir bound clicable para el archivo en Git");

        let click_res = state.handle_mouse_click(file_bound.start_line, 0);
        assert_eq!(
            click_res,
            Some(ClickAction::ToggleGitFileDiff(".env.secret".to_string()))
        );
        assert_eq!(state.selected_diff_file.as_deref(), Some(".env.secret"));
        assert_eq!(
            state.selected_diff_lines,
            vec!["[archivo sensible protegido - diff oculto]"]
        );

        // Renderizar con el diff activo y comprobar que aparece el aviso protegido
        let render_out2 = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            state.selected_diff_file.as_deref(),
            &state.selected_diff_lines,
            &state.hidden_cards,
            48,
        );
        let screen_clean = ui::strip_ansi(&render_out2.lines.join("\n"));
        assert!(screen_clean.contains("[archivo sensible protegido"));
    }

    #[test]
    fn test_collapsed_cards_atomic_persistence() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");

        let mut st = AppState::with_config(Some(cfg_path.clone()), None);
        assert!(!st.collapsed_cards[0]);
        st.toggle_card(0); // Colapsar "estado"
        st.toggle_card(5); // Colapsar "git"
        assert!(st.collapsed_cards[0]);
        assert!(st.collapsed_cards[5]);
        assert!(
            cfg_path.exists(),
            "El archivo de configuración debe haberse guardado"
        );

        // Recargar en un nuevo AppState y comprobar que recuerda las tarjetas colapsadas
        let st2 = AppState::with_config(Some(cfg_path), None);
        assert!(st2.collapsed_cards[0]);
        assert!(!st2.collapsed_cards[2]); // arranca expandido por defecto
        assert!(st2.collapsed_cards[5]);
        assert!(!st2.collapsed_cards[1]);
    }

    #[test]
    fn test_herdr_wire_event_parsing() {
        use hudr2::herdr::{HerdrClient, HerdrWireEvent};
        use serde_json::json;

        // Ambos formatos (guion bajo y punto) para agent_status_changed deben funcionar
        for ev_name in ["pane_agent_status_changed", "pane.agent_status_changed"] {
            let payload = json!({
                "event": ev_name,
                "data": { "pane_id": "w1:p2", "agent_status": "working" }
            });
            assert_eq!(
                HerdrClient::parse_wire_event(&payload),
                Some(HerdrWireEvent::StatusChanged {
                    pane_id: "w1:p2".to_string(),
                    agent_status: "working".to_string()
                })
            );
        }

        let closed = json!({
            "event": "pane_closed",
            "data": { "pane_id": "w1:p2" }
        });
        assert_eq!(
            HerdrClient::parse_wire_event(&closed),
            Some(HerdrWireEvent::PaneClosed("w1:p2".to_string()))
        );

        let started = json!({
            "result": { "type": "subscription_started" }
        });
        assert_eq!(
            HerdrClient::parse_wire_event(&started),
            Some(HerdrWireEvent::SubscriptionStarted)
        );
    }

    #[test]
    fn test_engram_handoff_summary_extraction_and_render() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        hudr2::engram::clear_engram_cache();

        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("engram.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        conn.execute_batch(
            "CREATE TABLE observations (
                id INTEGER PRIMARY KEY,
                project TEXT,
                type TEXT,
                content TEXT,
                created_at TEXT,
                deleted_at TEXT
            );
            CREATE TABLE sync_enrolled_projects (
                project TEXT PRIMARY KEY
            );
            INSERT INTO observations (id, project, type, content, created_at, deleted_at)
            VALUES (77, 'handoffproj', 'session_summary', '## Goal\nOptimizar hudr2 con eventos\n- Listo', '2026-11-06 12:00:00', NULL);",
        )
        .unwrap();
        drop(conn);

        unsafe {
            std::env::set_var("ENGRAM_DB_PATH", db_path.to_str().unwrap());
        }

        let proj_path = tmp.path().join("handoffproj");
        std::fs::create_dir_all(&proj_path).unwrap();
        let tele = hudr2::engram::read_engram_telemetry(proj_path.to_str().unwrap());
        assert!(tele.online);
        assert_eq!(tele.obs_count, 1);
        let handoff = tele
            .last_handoff
            .as_ref()
            .expect("debe extraer last_handoff");
        assert_eq!(handoff.id, 77);
        assert!(handoff.lines.iter().any(|l| l.contains("Optimizar hudr2")));

        let mut state = AppState::new();
        state.snapshot.engram = tele;
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let text = ui::strip_ansi(&render_out.lines.join("\n"));
        assert!(text.contains("Handoff #77"));
        assert!(text.contains("Optimizar hudr2"));

        hudr2::engram::clear_engram_cache();
        unsafe {
            std::env::remove_var("ENGRAM_DB_PATH");
        }
    }

    #[test]
    fn test_refresh_all_skips_redraw_when_snapshot_unchanged() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let temp_dir = tempfile::tempdir().unwrap();
        let fake_db = temp_dir.path().join("fake_opencode.db");
        std::fs::File::create(&fake_db).unwrap();
        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", fake_db.to_str().unwrap());
        }

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let app_state = std::sync::Arc::new(tokio::sync::RwLock::new(AppState::new()));
            {
                let mut state = app_state.write().await;
                state.snapshot.project_dir = temp_dir.path().to_str().unwrap().to_string();
            }
            hudr2::app::refresh_all(&app_state).await;

            {
                let mut state = app_state.write().await;
                state.needs_redraw = false;
            }

            // Segunda llamada consecutiva sin cambios en el estado subyacente:
            // needs_redraw debe mantenerse en false (cero redibujados redundantes)
            hudr2::app::refresh_all(&app_state).await;
            {
                let state = app_state.read().await;
                assert!(
                    !state.needs_redraw,
                    "refresh_all no debe forzar needs_redraw = true cuando el snapshot no cambió"
                );
            }
        });

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
    }

    #[test]
    fn test_dynamic_model_family_quota_health_claude_gpt_deepseek_gemini() {
        use hudr2::models::AccountQuota;
        use hudr2::quotas::{apply_quota_data, evaluate_account_for_model};

        let mut acc = AccountQuota {
            prefix: "proxy_acc".to_string(),
            auth_file: "proxy_acc.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 59m".to_string(),
            rem_wk: 100,
            reset_wk: "4d 23h".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![],
        };

        let payload = serde_json::json!({
            "groups": [
                {
                    "displayName": "Claude Models",
                    "buckets": [
                        { "window": "5h", "remainingFraction": 0.08, "resetTime": "2026-11-06T18:00:00Z" },
                        { "window": "weekly", "remainingFraction": 0.45, "resetTime": "2026-11-12T12:00:00Z" }
                    ]
                },
                {
                    "displayName": "DeepSeek Models",
                    "buckets": [
                        { "window": "5h", "remainingFraction": 0.25, "resetTime": "2026-11-06T18:00:00Z" },
                        { "window": "weekly", "remainingFraction": 0.80, "resetTime": "2026-11-12T12:00:00Z" }
                    ]
                }
            ]
        });

        apply_quota_data(&mut acc, &payload);

        // 1. Con modelo Claude: crítico (8% 5h <= 15%)
        let eff_cla = evaluate_account_for_model(&acc, "claude-sonnet-4-5");
        assert_eq!(eff_cla.family, "Claude");
        assert_eq!(eff_cla.rem_5h, 8);
        assert_eq!(eff_cla.rem_wk, 45);
        assert!(
            eff_cla.is_critical,
            "Claude al 8% debe marcarse crítico cuando la sesión usa Claude"
        );

        // 2. Con modelo GPT (compartiendo bucket con Claude cuando no hay bucket GPT separado): crítico (8%)
        let eff_gpt = evaluate_account_for_model(&acc, "gpt-4o");
        assert_eq!(eff_gpt.family, "GPT");
        assert_eq!(eff_gpt.rem_5h, 8);
        assert!(eff_gpt.is_critical);

        // 3. Con modelo DeepSeek: en warning (25% restante => 75% usado, entre 70% y 85%)
        let eff_ds = evaluate_account_for_model(&acc, "deepseek-r1");
        assert_eq!(eff_ds.family, "DeepSeek");
        assert_eq!(eff_ds.rem_5h, 25);
        assert!(!eff_ds.is_critical);
        assert!(eff_ds.is_warning);

        // 4. Renderizado UI en Integraciones cuando la sesión activa usa Claude:
        let mut state = AppState::new();
        state.snapshot.accounts.push(acc);
        state.snapshot.agent_session.model = "claude-sonnet-4-5".to_string();
        state.snapshot.agent_session.local_prefix = Some("proxy_acc".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("proxy_acc".to_string());

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen_clean = ui::strip_ansi(&render_out.lines.join("\n"));
        assert!(
            screen_clean.contains("! 1 crític"),
            "Integraciones debe mostrar '! 1 crític' cuando el modelo activo en sesión es Claude y su pool está al 8%"
        );
        assert!(screen_clean.contains("[AGOTÁNDOSE]"));
        assert!(screen_clean.contains("DeepSeek Wk"));
        assert!(screen_clean.contains("DeepSeek 5h"));
    }

    #[test]
    fn test_gemini_argon_separate_pools_and_active_model_sovereignty() {
        use hudr2::models::AccountQuota;
        use hudr2::quotas::{apply_quota_data, evaluate_account_for_model};
        use hudr2::state::AppState;

        let mut acc = AccountQuota {
            prefix: "agy3".to_string(),
            auth_file: "auth_agy3.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 59m".to_string(),
            rem_wk: 100,
            reset_wk: "4d 23h".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![],
        };

        // Payload idéntico al de Google CLIProxyAPI con Gemini Models, Claude/GPT y Gemini 4 Argon
        let payload = serde_json::json!({
            "description": "Within each group, models share a weekly limit and a 5-hour limit.",
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "description": "Models within this group: Gemini Flash, Gemini Pro",
                    "buckets": [
                        { "bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.4858, "resetTime": "2026-11-14T00:17:08Z" },
                        { "bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.9899, "resetTime": "2026-11-09T18:26:03Z" }
                    ]
                },
                {
                    "displayName": "Claude and GPT models",
                    "description": "Models within this group: Claude Opus, Claude Sonnet, GPT-OSS",
                    "buckets": [
                        { "bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 0.0003, "resetTime": "2026-11-12T13:37:58Z" },
                        { "bucketId": "3p-5h", "window": "5h", "remainingFraction": 1.0, "resetTime": "2026-11-09T18:29:20Z" }
                    ]
                },
                {
                    "displayName": "Gemini 4 Argon",
                    "description": "For paid Pro plans, Argon quota is separate.",
                    "buckets": [
                        { "bucketId": "gemini-argon-wtu-weekly", "window": "weekly", "remainingFraction": 0.0150, "resetTime": "2026-11-14T00:34:17Z" }
                    ]
                }
            ]
        });

        apply_quota_data(&mut acc, &payload);

        // 1. Verificar que Gemini base NO fue sobreescrito por Argon
        assert_eq!(
            acc.rem_5h, 99,
            "Gemini 5h debe reflejar Gemini Models (99%)"
        );
        assert_eq!(
            acc.rem_wk, 49,
            "Gemini Wk debe reflejar Gemini Models (49%), no el 2% de Argon"
        );
        assert!(
            !acc.is_critical,
            "La cuenta base Gemini no debe ser crítica con 49% restante"
        );

        // 2. Verificar que los pools incluyen Gemini, Claude y Argon por separado
        assert!(
            acc.pools
                .iter()
                .any(|p| p.label == "Gemini Wk" && p.percent == 49)
        );
        assert!(
            acc.pools
                .iter()
                .any(|p| p.label == "Gemini 5h" && p.percent == 99)
        );
        assert!(
            acc.pools
                .iter()
                .any(|p| p.label == "Claude Wk" && p.percent == 0)
        );
        assert!(
            acc.pools
                .iter()
                .any(|p| p.label == "Claude 5h" && p.percent == 100)
        );
        assert!(
            acc.pools
                .iter()
                .any(|p| p.label == "Argon Wk" && p.percent == 2)
        );
        // Argon no tiene bucket 5h en Pro plan, no debe inventarse
        assert!(!acc.pools.iter().any(|p| p.label == "Argon 5h"));

        // 3. Con modelo activo Gemini 3.8 Flash (High): la sesión es saludable, NO crítica
        let eff_gem = evaluate_account_for_model(&acc, "gemini-3.8-flash-high");
        assert_eq!(eff_gem.family, "Gemini");
        assert_eq!(eff_gem.rem_5h, 99);
        assert_eq!(eff_gem.rem_wk, 49);
        assert!(
            !eff_gem.is_critical,
            "Gemini Flash High no debe marcarse crítico por cuota de Argon"
        );
        assert!(!eff_gem.is_warning);

        // 4. Con cuentas Antigravity (agy3): la cuota principal soberana en Integraciones es GEMINI MODELS.
        // Incluso si la sesión activa usa Claude Opus o Gemini Argon, Integraciones evalúa la salud
        // global de la cuenta basándose en GEMINI MODELS (99% 5h, 49% Wk), sin alarmas falsas de [AGOTÁNDOSE].
        let eff_claude = evaluate_account_for_model(&acc, "claude-opus-5-5");
        assert_eq!(eff_claude.family, "Gemini");
        assert_eq!(eff_claude.rem_wk, 49);
        assert!(
            !eff_claude.is_critical,
            "Claude Opus como orquestador no debe marcar crítico agy3 en Integraciones"
        );

        let eff_argon = evaluate_account_for_model(&acc, "gemini-4-argon");
        assert_eq!(eff_argon.family, "Gemini");
        assert_eq!(eff_argon.rem_wk, 49);
        assert!(
            !eff_argon.is_critical,
            "Argon secundario no debe marcar crítico agy3 en Integraciones"
        );

        // 5. Renderizado en UI:
        // A) Cuando la sesión activa usa Claude Opus:
        let mut state = AppState::new();
        state.snapshot.accounts.push(acc.clone());
        state.snapshot.agent_session.model = "claude-opus-5-5".to_string();
        state.snapshot.agent_session.local_prefix = Some("agy3".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("agy3".to_string());

        let render_claude = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen_claude = ui::strip_ansi(&render_claude.lines.join("\n"));
        assert!(
            !screen_claude.contains("[AGOTÁNDOSE]"),
            "Integraciones no debe mostrar [AGOTÁNDOSE] para agy3 cuando se orquesta con Claude y Gemini Wk tiene 49%"
        );
        assert!(
            !screen_claude.contains("! 1 crític"),
            "Integraciones no debe alertar '! 1 crític' para agy3 cuando se orquesta con Claude"
        );
        // Los pools de Claude y Argon siguen visibles en la card de desglose de cuenta (Cuota de Modelos):
        assert!(screen_claude.contains("Gemini Wk"));
        assert!(screen_claude.contains("Claude Wk"));
        assert!(screen_claude.contains("Argon Wk"));

        // B) Cuando la sesión activa usa Gemini 3.8 Flash:
        state.snapshot.agent_session.model = "gemini-3.8-flash-high".to_string();
        let render_gemini = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen_gem = ui::strip_ansi(&render_gemini.lines.join("\n"));
        assert!(
            !screen_gem.contains("[AGOTÁNDOSE]"),
            "No debe mostrar [AGOTÁNDOSE] cuando se usa Gemini Flash y su cuota es 49%"
        );
        assert!(
            !screen_gem.contains("! 1 crític"),
            "Integraciones no debe alertar '! 1 crític' cuando el modelo activo es Gemini Flash"
        );
    }

    #[test]
    fn test_read_git_head_short_zero_subprocess_and_packed_refs() {
        use hudr2::git::{find_git_root_and_dir, read_git_head_short};

        let tmp = tempfile::tempdir().unwrap();
        let git_dir = tmp.path().join(".git");
        let heads_dir = git_dir.join("refs").join("heads");
        std::fs::create_dir_all(&heads_dir).unwrap();

        // 1. Referencia suelta en .git/refs/heads/main
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(
            heads_dir.join("main"),
            "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678\n",
        )
        .unwrap();
        assert_eq!(read_git_head_short(&git_dir).as_deref(), Some("a1b2c3d"));
        let (_, dir_gd) = find_git_root_and_dir(tmp.path().to_str().unwrap()).unwrap();
        assert_eq!(read_git_head_short(&dir_gd).as_deref(), Some("a1b2c3d"));

        // 2. Fallback a packed-refs cuando la rama no tiene archivo suelto
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/feature/telar\n").unwrap();
        std::fs::write(
            git_dir.join("packed-refs"),
            "# pack-refs with: peeled fully-peeled sorted\n9f8e7d6c5b4a39281726354433221100aabbccdd refs/heads/feature/telar\n",
        )
        .unwrap();
        assert_eq!(read_git_head_short(&git_dir).as_deref(), Some("9f8e7d6"));

        // 3. Detached HEAD directo (40 hex chars)
        std::fs::write(
            git_dir.join("HEAD"),
            "deadbeefcafebabe1234567890abcdef12345678\n",
        )
        .unwrap();
        assert_eq!(read_git_head_short(&git_dir).as_deref(), Some("deadbee"));

        // 4. Worktree con archivo .git apuntando a gitdir + commondir
        let wt_git_dir = git_dir.join("worktrees").join("wt1");
        std::fs::create_dir_all(&wt_git_dir).unwrap();
        std::fs::write(wt_git_dir.join("HEAD"), "ref: refs/heads/feature/telar\n").unwrap();
        std::fs::write(wt_git_dir.join("commondir"), "../..\n").unwrap();

        let wt_root = tmp.path().join("wt1_workspace");
        std::fs::create_dir_all(&wt_root).unwrap();
        std::fs::write(
            wt_root.join(".git"),
            format!("gitdir: {}\n", wt_git_dir.display()),
        )
        .unwrap();

        let (_, wt_gd) = find_git_root_and_dir(wt_root.to_str().unwrap()).unwrap();
        assert_eq!(read_git_head_short(&wt_gd).as_deref(), Some("9f8e7d6"));
    }

    #[test]
    fn test_cross_session_conflicts_radar_and_ui_alert() {
        use hudr2::git::detect_cross_session_conflicts;

        // 1. Detección entre dos sesiones con rutas normalizadas
        let s1 = vec!["./src\\ui.rs".to_string(), "src/main.rs".to_string()];
        let s2 = vec!["src/ui.rs".to_string(), "Cargo.toml".to_string()];
        let s3 = vec!["README.md".to_string()];

        let conflicts = detect_cross_session_conflicts(&[s1.clone(), s2]);
        assert_eq!(conflicts, vec!["src/ui.rs".to_string()]);

        let no_conflicts = detect_cross_session_conflicts(&[s1, s3]);
        assert!(no_conflicts.is_empty());

        // 2. Renderizado en la tarjeta Cambios (Git) respetando anchos estrechos y estándar
        let mut state = AppState::new();
        state.collapsed_cards[5] = false;
        state.snapshot.git.branch = "main".to_string();
        state.snapshot.git.cross_session_conflicts =
            vec!["src/ui.rs".to_string(), "src/git.rs".to_string()];

        for w in [36usize, 48usize] {
            let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, w);
            for line in &render_out.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let clean = ui::strip_ansi(&render_out.lines.join("\n"));
            assert!(clean.contains("! 2 colisión") || clean.contains("! CONFLICTO:"));
            assert!(clean.contains("src/ui.rs"));
        }
    }

    #[test]
    fn test_herdr_metadata_tokens_parsing_and_pi_live_telemetry() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::herdr::HerdrClient;
        use hudr2::models::AccountQuota;
        use hudr2::pi::try_read_pi_session;
        use serde_json::json;

        let pane_json = json!({
            "pane_id": "w1:p9",
            "tab_id": "w1:t1",
            "workspace_id": "w1",
            "cwd": "D:/telar_proj",
            "focused": true,
            "agent_status": "working",
            "agent": "pi",
            "tokens": {
                "profile": "cliproxy/agy2_1/claude-sonnet-4-5",
                "ctx_tok": "64000",
                "ctx_win": "200000",
                "tok_in": "52000",
                "tok_out": "12000",
                "cost": "0.185",
                "git_files": "4",
                "git_lines": "120",
                "todo_2": "prog:Integrar metadata_tokens",
                "todo_1": "done:Analizar TelarDev"
            }
        });

        let pane = HerdrClient::parse_pane_json(&pane_json).expect("debe parsear pane con tokens");
        assert_eq!(
            pane.tokens.get("ctx_tok").map(String::as_str),
            Some("64000")
        );

        let accounts = vec![AccountQuota {
            prefix: "agy2_1".to_string(),
            ..Default::default()
        }];

        let (_, ses) = try_read_pi_session(
            "D:/telar_proj",
            &[pane],
            &accounts,
            Some("w1:hud"),
            Some("w1:t1"),
        )
        .expect("debe construir sesión viva desde metadata_tokens sin requerir .jsonl en disco");

        assert_eq!(ses.model_short, "claude-sonnet-4-5");
        assert_eq!(ses.local_prefix.as_deref(), Some("agy2_1"));
        assert_eq!(ses.active_turn_tokens, 64_000);
        assert_eq!(ses.context_limit, 200_000);
        assert_eq!(ses.tokens_input, 52_000);
        assert_eq!(ses.tokens_output, 12_000);
        assert!((ses.cost - 0.185).abs() < 1e-6);
        assert_eq!(ses.attributed_changes.files_count, 4);
        assert_eq!(ses.attributed_changes.additions, 120);
        assert_eq!(ses.todos.len(), 2);
        assert_eq!(ses.todos[0].title, "Analizar TelarDev");
        assert_eq!(ses.todos[0].status, "done");
        assert_eq!(ses.todos[1].title, "Integrar metadata_tokens");
        assert_eq!(ses.todos[1].status, "in_progress");
    }

    #[test]
    fn test_quick_peek_modal_lifecycle_scroll_and_sensitive_guard() {
        let mut state = AppState::new();

        // 1. Archivo sensible siempre queda bloqueado en Quick Peek
        state.open_quick_peek(".env.production");
        let peek_sec = state.quick_peek.as_ref().expect("quick_peek debe abrirse");
        assert_eq!(
            peek_sec.lines,
            vec!["[archivo sensible protegido - diff oculto]"]
        );
        state.close_quick_peek();
        assert!(state.quick_peek.is_none());

        // 2. Quick Peek con múltiples líneas, scroll y cierre por clic en el modal
        state.quick_peek = Some(hudr2::state::QuickPeekState {
            title: "src/git.rs".to_string(),
            lines: (1..=20).map(|i| format!("+línea de prueba {i}")).collect(),
            scroll: 0,
        });

        state.scroll_down();
        assert_eq!(state.quick_peek.as_ref().unwrap().scroll, 2);
        state.scroll_up();
        assert_eq!(state.quick_peek.as_ref().unwrap().scroll, 0);

        let mut render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        ui::apply_quick_peek_overlay(
            &mut render_out,
            state.quick_peek.as_ref().unwrap(),
            0,
            48,
            24,
        );
        state.card_bounds = render_out.bounds.clone();

        let clean = ui::strip_ansi(&render_out.lines.join("\n"));
        assert!(clean.contains("Quick Peek"));
        assert!(clean.contains("src/git.rs"));
        assert!(clean.contains("+línea de prueba 1"));

        let close_bound = state
            .card_bounds
            .iter()
            .find(|b| b.action_type == Some("close_quick_peek"))
            .expect("debe existir bound para cerrar Quick Peek");
        let click_res = state.handle_mouse_click(close_bound.start_line, 0);
        assert_eq!(click_res, Some(ClickAction::CloseQuickPeek));
        assert!(state.quick_peek.is_none());
    }

    #[test]
    fn test_tarjetas_card_renders_and_toggles_visibility() {
        let mut state = AppState::new();
        // Expandir card de Personalizar (idx 12)
        state.collapsed_cards[12] = false;

        let render_out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let clean = ui::strip_ansi(&render_out.lines.join("\n"));

        // Comprobar que aparecen los items con sus casillas universales [x] sin símbolos rotos [?]
        assert!(
            clean.contains("Personalizar"),
            "debe mostrar el título Personalizar"
        );
        assert!(clean.contains("[x] Estado"));
        assert!(clean.contains("[x] Contexto"));
        assert!(clean.contains("[x] Proyecto"));
        assert!(
            !clean.contains("fija"),
            "la fila fija redundante fue removida"
        );
        assert!(
            !clean.contains("[x] Personalizar"),
            "no debe listar Personalizar dentro de Personalizar"
        );
        assert!(clean.contains("Nombre"), "debe incluir sección de Nombre");
        assert!(clean.contains("HUDR2"), "debe indicar nombre por defecto");
        assert!(
            clean.contains("[editar >]"),
            "debe mostrar botón interactivo de editar nombre"
        );
        assert!(
            clean.contains("Tema"),
            "debe incluir sección interactiva de Tema"
        );
        assert!(clean.contains("[cambiar >]"));

        // Ocultar card "proyecto"
        state.toggle_card_visibility("proyecto");
        assert!(state.is_card_hidden("proyecto"));

        let render_out_hidden = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let clean_hidden = ui::strip_ansi(&render_out_hidden.lines.join("\n"));

        // La tarjeta Proyecto NO debe renderizarse en absoluto
        assert!(!clean_hidden.contains("~ Proyecto ·"));
        // Pero en la card Personalizar debe figurar como [ ] Proyecto oculta
        assert!(clean_hidden.contains("[ ] Proyecto"));
        assert!(clean_hidden.contains("oculta"));

        // Reactivar "proyecto"
        state.toggle_card_visibility("proyecto");
        assert!(!state.is_card_hidden("proyecto"));

        let render_out_restored = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let clean_restored = ui::strip_ansi(&render_out_restored.lines.join("\n"));
        assert!(clean_restored.contains("[x] Proyecto"));
        assert!(clean_restored.contains("~ Proyecto ·"));
    }

    #[test]
    fn test_tarjetas_cannot_hide_itself() {
        let mut state = AppState::new();
        state.toggle_card_visibility("personalizar");
        assert!(
            !state.is_card_hidden("personalizar"),
            "Personalizar no puede ocultarse a sí misma"
        );
        // Compatibilidad hacia atrás con id legado
        state.toggle_card_visibility("tarjetas");
        assert!(
            !state.is_card_hidden("tarjetas"),
            "id legado tarjetas no puede ocultarse"
        );
    }

    #[test]
    fn test_tarjetas_mouse_click_toggles_visibility() {
        let mut state = AppState::new();
        state.collapsed_cards[12] = false; // Expandir

        let render_out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        state.card_bounds = render_out.bounds;

        // Buscar el bound de toggle para "engram"
        let engram_toggle = state
            .card_bounds
            .iter()
            .find(|b| {
                b.action_type == Some("toggle_card_visibility")
                    && b.action_path.as_deref() == Some("engram")
            })
            .expect("debe existir bound para alternar visibilidad de engram");

        let click_res = state.handle_mouse_click(engram_toggle.start_line, 0);
        assert_eq!(
            click_res,
            Some(ClickAction::ToggleCardVisibility("engram".to_string()))
        );
        assert!(
            state.is_card_hidden("engram"),
            "engram debe quedar oculto tras el clic"
        );
    }

    #[test]
    fn test_tarjetas_config_persistence() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");

        let mut st = AppState::with_config(Some(cfg_path.clone()), None);
        st.toggle_card_visibility("ecosystem");
        st.toggle_card_visibility("engram");
        if st.collapsed_cards[12] {
            st.toggle_card(12);
        }
        st.set_sidebar_name(Some("Mi Proyecto HUD".to_string()));
        st.cycle_theme(); // avanza a "linear"

        assert!(
            cfg_path.exists(),
            "hudr2.json debe existir tras persistencia atómica"
        );

        // Cargar en un nuevo AppState
        let st2 = AppState::with_config(Some(cfg_path), None);
        assert!(st2.is_card_hidden("ecosystem"));
        assert!(st2.is_card_hidden("engram"));
        assert!(!st2.is_card_hidden("estado"));
        assert!(!st2.collapsed_cards[12]); // recuerda el estado colapsado/expandido
        assert_eq!(st2.sidebar_name.as_deref(), Some("Mi Proyecto HUD"));
        assert_eq!(st2.theme.as_deref(), Some("linear"));
        assert_eq!(
            st2.snapshot.sidebar_name.as_deref(),
            Some("Mi Proyecto HUD")
        );
        assert_eq!(st2.snapshot.theme_name.as_deref(), Some("linear"));
    }

    #[test]
    fn test_sidebar_name_custom_style() {
        let mut snap = TelemetrySnapshot::default();
        let collapsed = [true; 13];

        // 1. Fallback por defecto: HUDR2
        let out_default = ui::render_screen(&snap, &collapsed, None, 48);
        let header_def = ui::strip_ansi(&out_default.lines[0]);
        assert!(header_def.contains(":: HUDR2 ::"));

        // 2. Nombre personalizado del sidebar
        snap.sidebar_name = Some("Gentle Shell".to_string());
        let out_custom = ui::render_screen(&snap, &collapsed, None, 48);
        let header_custom = ui::strip_ansi(&out_custom.lines[0]);
        assert!(header_custom.contains(":: Gentle Shell ::"));

        // 3. Personalizar card muestra el nombre y el botón interactivo de edición
        let mut collapsed_open = [true; 13];
        collapsed_open[12] = false;
        let out_card = ui::render_screen(&snap, &collapsed_open, None, 48);
        let clean_card = ui::strip_ansi(&out_card.lines.join("\n"));
        assert!(clean_card.contains("Nombre  Gentle Shell"));
        assert!(clean_card.contains("[editar >]"));

        // 4. Protección contra desbordamiento en anchos reducidos (ancho 20)
        snap.sidebar_name = Some("Nombre Extremadamente Largo Que Desborda El Panel".to_string());
        let out_narrow = ui::render_screen(&snap, &collapsed, None, 20);
        let narrow_header = &out_narrow.lines[0];
        assert!(
            ui::string_width(narrow_header) <= 20,
            "el header nunca debe exceder el ancho"
        );
    }

    #[test]
    fn test_personalizar_name_inline_editing_lifecycle() {
        let mut state = AppState::new();
        state.collapsed_cards[12] = false; // Expandir Personalizar

        // 1. Estado inicial
        assert!(!state.is_editing_sidebar_name);
        assert_eq!(state.name_input_buffer, "");
        assert_eq!(state.sidebar_name, None);

        // 2. Iniciar edición (tecla 'n' o clic en [editar >])
        state.start_edit_sidebar_name();
        assert!(state.is_editing_sidebar_name);
        assert_eq!(state.name_input_buffer, "HUDR2");
        assert!(state.snapshot.is_editing_name);

        // 3. Verificar renderizado en modo edición
        let render_edit = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let clean_edit = ui::strip_ansi(&render_edit.lines.join("\n"));
        assert!(clean_edit.contains("Nombre  > HUDR2_"));
        assert!(clean_edit.contains("[Enter|Esc]"));
        assert!(clean_edit.contains("Enter: guardar"));

        // 4. Modificar buffer y guardar
        state.update_name_input_buffer("Gentle Shell 3".to_string());
        state.commit_sidebar_name();

        assert!(!state.is_editing_sidebar_name);
        assert_eq!(state.sidebar_name.as_deref(), Some("Gentle Shell 3"));
        assert_eq!(
            state.snapshot.sidebar_name.as_deref(),
            Some("Gentle Shell 3")
        );
        assert!(
            state
                .flash_notice
                .as_ref()
                .unwrap()
                .contains("Gentle Shell 3")
        );

        // 5. Verificar que el header superior refleja el nuevo nombre
        let render_saved = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let header_line = ui::strip_ansi(&render_saved.lines[0]);
        assert!(header_line.contains(":: Gentle Shell 3 ::"));

        // 6. Iniciar edición de nuevo y cancelar con Esc
        state.start_edit_sidebar_name();
        assert_eq!(state.name_input_buffer, "Gentle Shell 3");
        state.update_name_input_buffer("Algo No Guardado".to_string());
        state.cancel_edit_sidebar_name();

        assert!(!state.is_editing_sidebar_name);
        assert_eq!(state.sidebar_name.as_deref(), Some("Gentle Shell 3"));

        // 7. Restablecer al nombre por defecto escribiendo vacío o HUDR2
        state.start_edit_sidebar_name();
        state.update_name_input_buffer("".to_string());
        state.commit_sidebar_name();

        assert_eq!(state.sidebar_name, None);
        assert!(state.flash_notice.as_ref().unwrap().contains("defecto"));
    }

    #[test]
    fn test_personalizar_mouse_interaction_and_double_click() {
        let mut state = AppState::new();
        state.collapsed_cards[12] = false;

        let render_out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        state.card_bounds = render_out.bounds;

        // 1. Clic simple en la fila Nombre ([editar >]) activa la edición
        let edit_row = state
            .card_bounds
            .iter()
            .find(|b| b.action_type == Some("edit_sidebar_name"))
            .expect("debe existir bound interactivo para editar nombre")
            .start_line;

        let click_action = state.handle_mouse_click(edit_row, 0);
        assert_eq!(click_action, Some(ClickAction::StartEditSidebarName));
        assert!(state.is_editing_sidebar_name);

        // Cancelar para probar doble clic
        state.cancel_edit_sidebar_name();
        assert!(!state.is_editing_sidebar_name);

        // 2. Doble clic en la tarjeta Personalizar activa la edición
        let card_header = state
            .card_bounds
            .iter()
            .find(|b| b.id == "personalizar" && b.action_type.is_none())
            .expect("debe existir bound de la card personalizar")
            .start_line;

        // Primer clic (colapsa la card)
        let _ = state.handle_mouse_click(card_header, 0);
        // Segundo clic rápido en la misma fila (dentro de 500ms) -> detectado como doble clic
        let dbl_click = state.handle_mouse_click(card_header, 0);
        assert_eq!(dbl_click, Some(ClickAction::StartEditSidebarName));
        assert!(state.is_editing_sidebar_name);
    }

    #[test]
    fn test_theme_cycle_interaction_and_persistence() {
        let mut state = AppState::new();
        state.collapsed_cards[12] = false; // Expandir Tarjetas

        let render_out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        state.card_bounds = render_out.bounds;

        // Buscar la línea de bound para ciclar tema
        let theme_start_line = state
            .card_bounds
            .iter()
            .find(|b| b.action_type == Some("cycle_theme"))
            .expect("debe existir bound interactivo para ciclar tema")
            .start_line;

        // Clic en la fila de tema
        let click_res = state.handle_mouse_click(theme_start_line, 0);
        assert_eq!(
            click_res,
            Some(ClickAction::CycleTheme("linear".to_string())),
            "primer ciclo debe avanzar a linear"
        );
        assert_eq!(state.theme.as_deref(), Some("linear"));
        assert_eq!(hudr2::theme::active_theme().id, "linear");
        assert!(
            state
                .flash_notice
                .as_ref()
                .unwrap()
                .contains("Linear Studio")
        );

        // Siguiente ciclo avanza a "cyber"
        let click_res2 = state.handle_mouse_click(theme_start_line, 0);
        assert_eq!(
            click_res2,
            Some(ClickAction::CycleTheme("cyber".to_string()))
        );
        assert_eq!(state.theme.as_deref(), Some("cyber"));
        assert_eq!(hudr2::theme::active_theme().id, "cyber");
    }

    #[test]
    fn test_responsive_compact_layout_and_shortened_labels() {
        let mut state = AppState::new();
        // Expandir tarjetas clave para comprobar el layout compacto
        state.collapsed_cards[3] = false; // Integraciones
        state.collapsed_cards[5] = false; // Cuota de Modelos
        state.collapsed_cards[8] = false; // Engram
        state.collapsed_cards[12] = false; // Personalizar

        // Configurar cuentas con error de expirado
        let mut acc = hudr2::models::AccountQuota {
            prefix: "agy".to_string(),
            has_error: true,
            error_msg: "expirado".to_string(),
            ..Default::default()
        };
        acc.pools.push(hudr2::models::QuotaPool {
            label: "Gemini Wk".to_string(),
            percent: 100,
            reset: "4d 23h".to_string(),
            pace: "~0%".to_string(),
        });
        state.snapshot.accounts = vec![acc];
        state.snapshot.engram.online = true;
        state.snapshot.engram.obs_count = 12;

        for w in [32usize, 34usize, 36usize, 38usize, 42usize, 48usize] {
            let render_out = ui::render_screen_with_diff(
                &state.snapshot,
                &state.collapsed_cards,
                None,
                None,
                &[],
                &state.hidden_cards,
                w,
            );
            for line in &render_out.lines {
                let lw = ui::string_width(line);
                assert!(
                    lw <= w,
                    "En ancho {w}, línea excede con ancho {lw}: {}",
                    ui::strip_ansi(line)
                );
            }
            let clean = ui::strip_ansi(&render_out.lines.join("\n"));
            if w >= 34 {
                assert!(
                    clean.contains("[expirado]"),
                    "Debe mostrar [expirado] conciso en ancho {w}"
                );
            } else {
                assert!(
                    clean.contains("[exp]"),
                    "Debe mostrar [exp] ultra-compacto en ancho ultra-estrecho {w}"
                );
            }
            assert!(
                !clean.contains("[token expirado]"),
                "No debe usar la frase larga [token expirado] que desborda el panel"
            );
            assert!(
                clean.contains("Personalizar"),
                "Debe mostrar card Personalizar en ancho {w}"
            );
        }
    }

    #[test]
    fn test_header_banner_renders_only_hudr2_without_gentleman() {
        let state = AppState::new();
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 44);

        assert!(render_out.lines[0].contains(":: HUDR2 ::"));
        assert!(!render_out.lines[0].contains("GENTLEMAN"));
    }

    #[test]
    fn test_opencode_modern_schema_session_part_and_cpamc_attribution() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        // 1. Crear esquema moderno OpenCode 1.19+ (session, message, part)
        conn.execute(
            "CREATE TABLE session (
                id TEXT PRIMARY KEY,
                project_id TEXT,
                directory TEXT,
                title TEXT,
                model TEXT,
                cost REAL DEFAULT 0,
                tokens_input INTEGER DEFAULT 0,
                tokens_output INTEGER DEFAULT 0,
                tokens_reasoning INTEGER DEFAULT 0,
                tokens_cache_read INTEGER DEFAULT 0,
                tokens_cache_write INTEGER DEFAULT 0,
                time_created INTEGER,
                time_updated INTEGER,
                time_archived INTEGER
            )",
            [],
        )
        .unwrap();

        conn.execute(
            "CREATE TABLE message (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                type TEXT,
                data TEXT,
                time_created INTEGER,
                time_updated INTEGER
            )",
            [],
        )
        .unwrap();

        conn.execute(
            "CREATE TABLE part (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                message_id TEXT,
                type TEXT,
                data TEXT,
                time_created INTEGER,
                time_updated INTEGER
            )",
            [],
        )
        .unwrap();

        let target_dir = "d:/proyectosai/ai_video_studio_app";
        let now = 1715000000;

        conn.execute(
            "INSERT INTO session (id, directory, title, model, cost, tokens_input, tokens_output, time_created, time_updated, time_archived)
             VALUES ('ses_modern_test', ?, 'Refactor Task', 'gemini-3.8-flash-high (cuenta4)', 0.045, 12500, 1450, ?, ?, NULL)",
            rusqlite::params![target_dir, now - 100, now],
        )
        .unwrap();

        // Agregar una parte de herramienta
        conn.execute(
            "INSERT INTO part (id, session_id, message_id, type, data, time_created, time_updated)
             VALUES ('part_1', 'ses_modern_test', 'msg_1', 'tool', '{\"name\":\"read_file\",\"state\":{\"input\":{\"path\":\"src/main.rs\"}}}', ?, ?)",
            rusqlite::params![now - 50, now - 50],
        )
        .unwrap();

        // Agregar una parte de edición
        conn.execute(
            "INSERT INTO part (id, session_id, message_id, type, data, time_created, time_updated)
             VALUES ('part_2', 'ses_modern_test', 'msg_1', 'tool', '{\"name\":\"edit_file\",\"state\":{\"input\":{\"file_path\":\"src/lib.rs\"}}}', ?, ?)",
            rusqlite::params![now - 40, now - 40],
        )
        .unwrap();

        // Agregar una parte de finalización con tokens
        conn.execute(
            "INSERT INTO part (id, session_id, message_id, type, data, time_created, time_updated)
             VALUES ('part_3', 'ses_modern_test', 'msg_1', 'step-finish', '{\"tokens\":{\"input\":12500,\"output\":1450,\"reasoning\":200,\"cache\":{\"read\":1000,\"write\":0}}}', ?, ?)",
            rusqlite::params![now - 10, now - 10],
        )
        .unwrap();

        drop(conn);

        // Configurar variable de entorno para que hudr2 use esta base de datos
        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }
        hudr2::opencode::clear_message_stats_cache();

        let accounts = vec![
            hudr2::models::AccountQuota {
                prefix: "cuenta1".to_string(),
                ..Default::default()
            },
            hudr2::models::AccountQuota {
                prefix: "cuenta4".to_string(),
                ..Default::default()
            },
        ];

        let panes = vec![HerdrPane {
            pane_id: "w19:p1".to_string(),
            cwd: Some(target_dir.to_string()),
            agent_status: Some("working".to_string()),
            ..Default::default()
        }];

        let session =
            hudr2::opencode::read_opencode_session(target_dir, &panes, &accounts, None, None);

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
        hudr2::opencode::clear_message_stats_cache();

        assert_eq!(session.local_prefix.as_deref(), Some("cuenta4"));
        assert!(session.all_active_prefixes.contains("cuenta4"));
        assert_eq!(session.model, "gemini-3.8-flash-high");
        assert_eq!(session.tokens_input, 12500);
        assert_eq!(session.tokens_output, 1450);
        assert_eq!(session.active_turn_tokens, 12500 + 1450 + 200 + 1000);
        assert_eq!(session.tool_reads, 1);
        assert_eq!(session.tool_writes, 1);
        assert_eq!(session.attributed_changes.files_count, 1);
    }

    #[test]
    fn test_opencode_dual_schema_precedence_session_over_stale_session_v2() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        conn.execute(
            "CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY,
                directory TEXT,
                title TEXT,
                model TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                time_archived INTEGER
            )",
            [],
        )
        .unwrap();

        conn.execute(
            "CREATE TABLE session (
                id TEXT PRIMARY KEY,
                directory TEXT,
                title TEXT,
                model TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                time_archived INTEGER
            )",
            [],
        )
        .unwrap();

        let target_dir = "d:/social-hub-pro";
        let stale_time = 10000;
        let modern_time = 50000;

        conn.execute(
            "INSERT INTO session_v2 (id, directory, title, model, time_created, time_updated, time_archived)
             VALUES ('stale_ses', ?, 'Old Task', 'cuenta1/gemini-2.5-pro', ?, ?, NULL)",
            rusqlite::params![target_dir, stale_time, stale_time],
        )
        .unwrap();

        conn.execute(
            "INSERT INTO session (id, directory, title, model, time_created, time_updated, time_archived)
             VALUES ('active_ses', ?, 'Modern Task', 'gemini-3.8-flash-high (cuenta4)', ?, ?, NULL)",
            rusqlite::params![target_dir, modern_time, modern_time],
        )
        .unwrap();

        assert_eq!(
            hudr2::opencode::resolve_session_table_name(&conn),
            "session"
        );

        drop(conn);

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }
        hudr2::opencode::clear_message_stats_cache();

        let accounts = vec![
            hudr2::models::AccountQuota {
                prefix: "cuenta1".to_string(),
                ..Default::default()
            },
            hudr2::models::AccountQuota {
                prefix: "cuenta4".to_string(),
                ..Default::default()
            },
        ];

        let panes = vec![HerdrPane {
            pane_id: "w1:p1".to_string(),
            cwd: Some(target_dir.to_string()),
            ..Default::default()
        }];

        let session =
            hudr2::opencode::read_opencode_session(target_dir, &panes, &accounts, None, None);

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
        hudr2::opencode::clear_message_stats_cache();

        assert_eq!(session.local_prefix.as_deref(), Some("cuenta4"));
        assert!(session.all_active_prefixes.contains("cuenta4"));
        assert_eq!(session.model, "gemini-3.8-flash-high");
    }

    #[test]
    fn test_cpamc_and_parentheses_prefix_attribution_with_accounts() {
        let known = vec![
            "cuenta1".to_string(),
            "cuenta4".to_string(),
            "cuenta9".to_string(),
        ];

        assert_eq!(
            extract_prefix("", "gemini-3.8-flash-high (cuenta4)", &known).as_deref(),
            Some("cuenta4")
        );
        assert_eq!(
            extract_prefix("", "claude-3-5-sonnet [cuenta9]", &known).as_deref(),
            Some("cuenta9")
        );
        assert_eq!(
            extract_prefix("", "cpamc/cuenta4/gemini-3.8-flash-high", &known).as_deref(),
            Some("cuenta4")
        );
        assert_eq!(
            extract_prefix("", "cpamc:cuenta1:gemini-2.5-pro", &known).as_deref(),
            Some("cuenta1")
        );
        assert_eq!(
            hudr2::opencode::clean_model_name(
                "{\"id\":\"cuenta4/gemini-3.8-flash-high\",\"providerID\":\"cpamc\"}"
            ),
            "cuenta4/gemini-3.8-flash-high"
        );
        assert_eq!(
            hudr2::opencode::clean_model_name("gemini-3.8-flash-high (cuenta4)"),
            "gemini-3.8-flash-high"
        );
    }

    #[test]
    fn test_opencode_upgraded_db_coexisting_legacy_tables_and_message_data_hydration() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();

        // 1. Tablas legacy coexistentes con datos viejos de cuenta1 (caso real tras upgrade de OpenCode)
        conn.execute_batch(
            "CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY,
                agent TEXT,
                model TEXT,
                directory TEXT,
                title TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                time_archived INTEGER
            );
            CREATE TABLE session_message (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                type TEXT,
                data TEXT,
                time_created INTEGER
            );
            CREATE TABLE session_part (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                message_id TEXT,
                type TEXT,
                data TEXT,
                time_created INTEGER
            );
            -- 2. Esquema Drizzle real de OpenCode 1.19+ (SIN columnas agent/model/tokens en session, y SIN type en message/part)
            CREATE TABLE session (
                id TEXT PRIMARY KEY,
                directory TEXT,
                title TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                time_archived INTEGER
            );
            CREATE TABLE message (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                data TEXT
            );
            CREATE TABLE part (
                id TEXT PRIMARY KEY,
                message_id TEXT,
                session_id TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                data TEXT
            );",
        )
        .unwrap();

        let target_dir = "d:/social-hub-pro";
        conn.execute(
            "INSERT INTO session_v2 VALUES ('ses_old', 'sdd-orchestrator-cuenta1', 'cuenta1/gemini-2.5-pro', ?, 'Vieja', 1000, 2000, NULL)",
            [target_dir],
        )
        .unwrap();

        conn.execute(
            "INSERT INTO session VALUES ('ses_live_cpamc', ?, 'Social Hub', 50000, 60000, NULL)",
            [target_dir],
        )
        .unwrap();

        // Mensaje de usuario + mensaje de asistente con providerID=cpamc y modelID=cuenta4/...
        conn.execute(
            "INSERT INTO message VALUES ('msg_u1', 'ses_live_cpamc', 50100, 50100, ?)",
            [r#"{"id":"msg_u1","role":"user","agent":"Gentle-Orchestrator","model":{"providerID":"cpamc","modelID":"cuenta4/gemini-3.8-flash-high"}}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO message VALUES ('msg_a1', 'ses_live_cpamc', 50200, 50200, ?)",
            [r#"{"id":"msg_a1","role":"assistant","mode":"Gentle-Orchestrator","providerID":"cpamc","modelID":"cuenta4/gemini-3.8-flash-high","cost":0.021,"tokens":{"input":12000,"output":1500,"reasoning":500,"cache":{"read":146100,"write":0}}}"#],
        )
        .unwrap();

        // Partes: un turno viejo (4k) y uno reciente (160.1k) + edit con filePath camelCase (sin columna SQL `type`)
        conn.execute(
            "INSERT INTO part VALUES ('prt_old', 'msg_a0', 'ses_live_cpamc', 50050, 50050, ?)",
            [r#"{"type":"step-finish","tokens":{"input":3000,"output":1000}}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO part VALUES ('prt_edit', 'msg_a1', 'ses_live_cpamc', 50150, 50150, ?)",
            [r#"{"type":"tool","tool":"edit","state":{"input":{"filePath":"src/social.ts"}}}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO part VALUES ('prt_new', 'msg_a1', 'ses_live_cpamc', 50250, 50250, ?)",
            [r#"{"type":"step-finish","tokens":{"input":12000,"output":1500,"reasoning":500,"cache":{"read":146100,"write":0}}}"#],
        )
        .unwrap();
        drop(conn);

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }
        hudr2::opencode::clear_message_stats_cache();

        let accounts = vec![
            hudr2::models::AccountQuota {
                prefix: "cuenta1".to_string(),
                rem_5h: 100,
                rem_wk: 100,
                reset_5h: "4h 59m".to_string(),
                reset_wk: "6d 23h".to_string(),
                ..Default::default()
            },
            hudr2::models::AccountQuota {
                prefix: "cuenta2".to_string(),
                rem_5h: 98,
                rem_wk: 99,
                reset_5h: "4h 50m".to_string(),
                reset_wk: "6d 20h".to_string(),
                ..Default::default()
            },
            hudr2::models::AccountQuota {
                prefix: "cuenta4".to_string(),
                rem_5h: 10,
                rem_wk: 80,
                is_critical: true,
                reset_5h: "2h 10m".to_string(),
                reset_wk: "5d 10h".to_string(),
                ..Default::default()
            },
        ];

        let panes = vec![HerdrPane {
            pane_id: "w19:p1".to_string(),
            cwd: Some(target_dir.to_string()),
            agent_status: Some("working".to_string()),
            ..Default::default()
        }];

        let session =
            hudr2::opencode::read_opencode_session(target_dir, &panes, &accounts, None, None);

        assert_eq!(session.local_prefix.as_deref(), Some("cuenta4"));
        assert!(session.all_active_prefixes.contains("cuenta4"));
        assert!(!session.all_active_prefixes.contains("cuenta1"));
        assert_eq!(session.agent, "Gentle-Orchestrator");
        assert_eq!(session.model_short, "gemini-3.8-flash-high");
        assert_eq!(session.active_turn_tokens, 160_100);
        assert_eq!(session.tokens_input, 12_000);
        assert_eq!(session.tokens_output, 2_000);
        assert!((session.cost - 0.021).abs() < 1e-6);
        assert_eq!(session.tool_writes, 1);
        assert_eq!(session.attributed_changes.files_count, 1);

        // Probar migración crítica en esquema `session` sin columna SQL `model` preservando `cpamc`
        let (migrated, notice) = hudr2::cleanup::migrate_critical_sessions_for_model(
            target_dir,
            &accounts,
            &session.all_active_prefixes,
            &session.model,
        );
        assert_eq!(migrated, 1, "Debe migrar ses_live_cpamc: {notice}");
        assert!(notice.contains("cuenta1"));

        hudr2::opencode::clear_message_stats_cache();
        let post_mig =
            hudr2::opencode::read_opencode_session(target_dir, &panes, &accounts, None, None);
        assert_eq!(post_mig.local_prefix.as_deref(), Some("cuenta1"));

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
        hudr2::opencode::clear_message_stats_cache();
    }

    #[test]
    fn test_quota_disk_cache_50_accounts_scaling_reset_expiry_and_429_circuit_breaker() {
        use hudr2::app::select_accounts_for_refresh;
        use hudr2::models::AccountQuota;
        use hudr2::quotas::{
            UNFETCHED_RESET, clear_quota_runtime_cache, hydrate_accounts_from_cache,
            is_rate_limit_cooling_down, quota_cache_path_for, record_cached_quota_at,
            trigger_rate_limit_cooldown,
        };
        use serde_json::json;
        use std::collections::HashSet;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_quota_runtime_cache();

        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");
        let cache_path = quota_cache_path_for(&cfg_path);
        let now = chrono::Utc::now().timestamp();
        let future_iso = (chrono::Utc::now() + chrono::Duration::hours(4)).to_rfc3339();
        let expired_iso = (chrono::Utc::now() - chrono::Duration::minutes(2)).to_rfc3339();

        // 1. Poblar 49 cuentas en caché en disco y dejar cuenta50 nueva sin consultar ("...")
        for i in 1..=49 {
            let pfx = format!("cuenta{i:02}");
            let auth_path = tmp.path().join(format!("{pfx}.json"));
            std::fs::write(&auth_path, r#"{"access_token":"tok"}"#).unwrap();

            let mut acc = AccountQuota {
                prefix: pfx,
                auth_file: auth_path.to_string_lossy().to_string(),
                reset_5h: UNFETCHED_RESET.to_string(),
                reset_wk: UNFETCHED_RESET.to_string(),
                ..Default::default()
            };

            let (fetched_at, reset_iso, frac) = if i == 12 {
                // Ventana vencida: se consultó hace 1h y su resetTime ya pasó hace 2m
                (now - 3600, expired_iso.as_str(), 0.20)
            } else {
                (now - 300, future_iso.as_str(), 0.96)
            };

            record_cached_quota_at(
                &mut acc,
                &json!({
                    "groups": [{
                        "displayName": "Gemini",
                        "buckets": [
                            {"window": "5h", "remainingFraction": frac, "resetTime": reset_iso},
                            {"window": "weekly", "remainingFraction": 0.98, "resetTime": future_iso}
                        ]
                    }]
                }),
                fetched_at,
                Some(&cache_path),
            );
        }
        assert!(
            cache_path.exists(),
            "quotas_cache.json debe persistirse en disco"
        );

        // 2. Simular arranque en frío de otra instancia/panel en Herdr con las 50 cuentas
        clear_quota_runtime_cache();
        let mut cold_accounts: Vec<AccountQuota> = (1..=50)
            .map(|i| {
                let pfx = format!("cuenta{i:02}");
                let auth_path = tmp.path().join(format!("{pfx}.json"));
                if i == 50 {
                    std::fs::write(&auth_path, r#"{"access_token":"tok50"}"#).unwrap();
                }
                AccountQuota {
                    prefix: pfx,
                    auth_file: auth_path.to_string_lossy().to_string(),
                    rem_5h: 100,
                    rem_wk: 100,
                    reset_5h: UNFETCHED_RESET.to_string(),
                    reset_wk: UNFETCHED_RESET.to_string(),
                    ..Default::default()
                }
            })
            .collect();

        hydrate_accounts_from_cache(&mut cold_accounts, Some(&cache_path));
        assert_eq!(
            cold_accounts[3].rem_5h, 96,
            "cuenta04 debe hidratar 96% en 0ms"
        );
        assert_ne!(cold_accounts[3].reset_5h, UNFETCHED_RESET);
        assert_eq!(
            cold_accounts[49].reset_5h, UNFETCHED_RESET,
            "cuenta50 sigue nueva"
        );

        // A selective sweep must not wake an expired or unfetched inactive account.
        let mut active = HashSet::new();
        active.insert("cuenta04".to_string());
        let selected_r =
            select_accounts_for_refresh(&cold_accounts, Some("cuenta04"), &active, false, false);
        let prefixes_r: Vec<&str> = selected_r.iter().map(|a| a.prefix.as_str()).collect();
        assert_eq!(
            prefixes_r,
            vec!["cuenta04"],
            "Only the selected session is eligible; cache expiry does not authorize network traffic"
        );

        // 4. Comando 'a' (auditar todas): selecciona las 50 pero poniendo cuenta04 en idx 0
        let selected_a =
            select_accounts_for_refresh(&cold_accounts, Some("cuenta04"), &active, true, false);
        assert_eq!(selected_a.len(), 50);
        assert_eq!(selected_a[0].prefix, "cuenta04");

        // 5. Freno ante HTTP 429: corta de inmediato las 49 inactivas
        trigger_rate_limit_cooldown(60);
        assert!(is_rate_limit_cooling_down());
        let selected_429 = select_accounts_for_refresh(
            &cold_accounts,
            Some("cuenta04"),
            &active,
            true,
            is_rate_limit_cooling_down(),
        );
        assert_eq!(selected_429.len(), 1);
        assert_eq!(selected_429[0].prefix, "cuenta04");

        clear_quota_runtime_cache();
    }

    #[test]
    fn test_yellow_zone_migration_candidate_prewarming_and_unfetched_exclusion() {
        use hudr2::app::select_yellow_zone_prewarm_candidates;
        use hudr2::cleanup::get_best_healthy_target_prefix_for_model;
        use hudr2::models::AccountQuota;
        use hudr2::quotas::{
            UNFETCHED_RESET, clear_quota_runtime_cache, record_cached_quota_at,
            sync_account_health_for_model,
        };
        use serde_json::json;
        use std::collections::HashSet;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_quota_runtime_cache();

        let now = chrono::Utc::now().timestamp();
        let future_iso = (chrono::Utc::now() + chrono::Duration::hours(3)).to_rfc3339();
        let make_quota_json = |frac_5h: f64, frac_wk: f64| {
            json!({
                "groups": [{
                    "displayName": "Gemini",
                    "buckets": [
                        {"window": "5h", "remainingFraction": frac_5h, "resetTime": future_iso},
                        {"window": "weekly", "remainingFraction": frac_wk, "resetTime": future_iso}
                    ]
                }]
            })
        };

        // cuenta1: activa en ZONA AMARILLA (25% libre -> 75% usado -> is_warning = true, no crítica aún)
        let mut c1 = AccountQuota {
            prefix: "cuenta1".to_string(),
            ..Default::default()
        };
        record_cached_quota_at(&mut c1, &make_quota_json(0.25, 0.90), now - 30, None);
        sync_account_health_for_model(&mut c1, "gemini-3.8-flash-high");
        assert!(c1.is_warning && !c1.is_critical);

        // cuenta2: pendiente sin consultar ("...") con 100% provisional — NO debe ganarle a cuentas verificadas
        let c2 = AccountQuota {
            prefix: "cuenta2".to_string(),
            rem_5h: 100,
            rem_wk: 100,
            reset_5h: UNFETCHED_RESET.to_string(),
            reset_wk: UNFETCHED_RESET.to_string(),
            ..Default::default()
        };

        // cuenta3: verificada hace 25 min (> 10 min -> requiere pre-validación), 96% libre
        let mut c3 = AccountQuota {
            prefix: "cuenta3".to_string(),
            ..Default::default()
        };
        record_cached_quota_at(&mut c3, &make_quota_json(0.96, 0.98), now - 1500, None);

        // cuenta4: verificada hace 2 min (< 10 min -> YA está fresca y lista), 92% libre
        let mut c4 = AccountQuota {
            prefix: "cuenta4".to_string(),
            ..Default::default()
        };
        record_cached_quota_at(&mut c4, &make_quota_json(0.92, 0.95), now - 120, None);

        // cuenta5: verificada hace 30 min (> 10 min -> requiere pre-validación), 88% libre
        let mut c5 = AccountQuota {
            prefix: "cuenta5".to_string(),
            ..Default::default()
        };
        record_cached_quota_at(&mut c5, &make_quota_json(0.88, 0.90), now - 1800, None);

        let mut accounts = vec![c1, c2, c3, c4, c5];
        let mut active = HashSet::new();
        active.insert("cuenta1".to_string());

        // 1. La sugerencia de migración debe preferir cuenta3 (verificada 96%) sobre cuenta2 ("..." 100% falso)
        assert_eq!(
            get_best_healthy_target_prefix_for_model(&accounts, &active, "gemini-3.8-flash-high"),
            "cuenta3"
        );

        // 2. En zona amarilla, cuenta4 ya es fresca (<10m); deben encolarse cuenta3 y cuenta5 antes que cuenta2
        let prewarm = select_yellow_zone_prewarm_candidates(
            &accounts,
            &active,
            "gemini-3.8-flash-high",
            600,
            3,
        );
        let prewarm_pfxs: Vec<&str> = prewarm.iter().map(|a| a.prefix.as_str()).collect();
        assert!(
            !prewarm_pfxs.contains(&"cuenta4"),
            "cuenta4 ya estaba fresca (<10m), no debe re-consultarse"
        );
        assert_eq!(prewarm_pfxs[0], "cuenta3");
        assert_eq!(prewarm_pfxs[1], "cuenta5");

        // 3. Una vez pre-validadas cuenta3 y cuenta5 en segundo plano, ya hay 3 candidatas frescas -> 0 consultas extra
        record_cached_quota_at(&mut accounts[2], &make_quota_json(0.95, 0.98), now, None);
        record_cached_quota_at(&mut accounts[4], &make_quota_json(0.87, 0.90), now, None);
        let prewarm_after = select_yellow_zone_prewarm_candidates(
            &accounts,
            &active,
            "gemini-3.8-flash-high",
            600,
            3,
        );
        assert!(
            prewarm_after.is_empty(),
            "Con 3 candidatas frescas confirmadas en zona amarilla, no debe hacer más llamadas"
        );

        clear_quota_runtime_cache();
    }

    #[tokio::test]
    async fn test_cpamc_sync_integrations_and_gentle_orchestrator_audit() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req_str = String::from_utf8_lossy(&buf[..n]);
            assert!(
                req_str
                    .to_ascii_lowercase()
                    .contains("authorization: bearer cpamc-key-test"),
                "Debe enviar el apiKey del bloque provider.cpamc: {req_str}"
            );
            let body = r#"{"data":[{"id":"cuenta4/gemini-3.8-flash-high"},{"id":"cuenta4/claude-sonnet-4-6"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("opencode.json");
        let initial_cfg = serde_json::json!({
            "provider": {
                "cpamc": {
                    "options": {
                        "apiKey": "cpamc-key-test",
                        "baseURL": format!("http://{addr}/v1")
                    }
                }
            },
            "agent": {
                "gentle-orchestrator-cuenta4": { "model": "" },
                "sdd-orchestrator-cuenta4": { "model": "" }
            }
        });
        std::fs::write(
            &cfg_path,
            serde_json::to_string_pretty(&initial_cfg).unwrap(),
        )
        .unwrap();

        let res = hudr2::sync::sync_integrations_for_path(&cfg_path)
            .await
            .expect("sync con provider.cpamc debe completarse sin error");
        server.await.unwrap();

        assert_eq!(res.total_models, 2);
        assert_eq!(res.added_models, 2);
        assert_eq!(res.audited_orchestrators, 2);

        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
        assert!(saved["provider"]["cpamc"]["models"]["cuenta4/gemini-3.8-flash-high"].is_object());
        assert_eq!(
            saved["agent"]["gentle-orchestrator-cuenta4"]["model"].as_str(),
            Some("cpamc/cuenta4/gemini-3.8-flash-high")
        );
        assert_eq!(
            saved["agent"]["sdd-orchestrator-cuenta4"]["model"].as_str(),
            Some("cpamc/cuenta4/gemini-3.8-flash-high")
        );
    }

    #[test]
    fn test_wal_mtime_precedence_and_footer_a_r_shortcuts() {
        let tmp = tempfile::tempdir().unwrap();
        let db_file = tmp.path().join("opencode.db");
        let wal_file = tmp.path().join("opencode.db-wal");
        std::fs::write(&db_file, b"sqlite").unwrap();
        let m1 = hudr2::paths::db_effective_mtime(&db_file).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(25));
        std::fs::write(&wal_file, b"wal-newer").unwrap();
        let m2 = hudr2::paths::db_effective_mtime(&db_file).unwrap();
        assert!(
            m2 >= m1,
            "db_effective_mtime debe considerar opencode.db-wal"
        );

        let state = AppState::new();
        for w in [36usize, 44, 48] {
            let out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, w);
            for line in &out.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Ninguna línea puede exceder {w} columnas: {}",
                    ui::strip_ansi(line)
                );
            }
            let plain = ui::strip_ansi(&out.lines.join("\n"));
            assert!(
                !plain.contains("[sincronizar]"),
                "Integraciones no debe renderizar el botón >> [sincronizar]"
            );
            assert!(
                out.bounds.iter().all(|b| b.id != "sync_integrations"),
                "No debe quedar bound clicable huérfano sync_integrations"
            );
            if w >= 44 {
                assert!(
                    plain.contains("s: sync")
                        && plain.contains("r: act")
                        && plain.contains("a: auditar")
                );
            }
        }
    }

    #[test]
    fn test_utf8_folder_truncation_active_telemetry_proyecto_fallback_and_tools_visibility() {
        use hudr2::herdr::HerdrClient;
        use hudr2::models::SessionTodo;

        // 1. F-02: extracción de pane_id en formatos JSON de Herdr/Telar
        let split_json = serde_json::json!({
            "result": { "pane": { "pane_id": "w1:p9" } }
        });
        assert_eq!(
            HerdrClient::extract_split_pane_id(&split_json).as_deref(),
            Some("w1:p9")
        );

        // 2. F-01 + A1 + F-03: carpeta multibyte >18 bytes en límite UTF-8, thinking_level, todos, tool_bash y fallback project_dir
        let mut state = AppState::new();
        state.snapshot.project_dir =
            "D:/proyectos/documentaci\u{00f3}n_t\u{00e9}cnica_avanzada".to_string();
        state.snapshot.agent_session.model_short = "gemini-3.8-flash-h".to_string();
        state.snapshot.agent_session.thinking_level = Some("high".to_string());
        state.snapshot.agent_session.tool_bash = 7;
        state.snapshot.agent_session.todos = vec![
            SessionTodo {
                title: "Auditar UTF-8".to_string(),
                status: "done".to_string(),
            },
            SessionTodo {
                title: "Conectar UI de telemetr\u{00ed}a".to_string(),
                status: "in_progress".to_string(),
            },
            SessionTodo {
                title: "Subir commit".to_string(),
                status: "pending".to_string(),
            },
        ];
        // Expandir Proyecto (idx 2) mientras tree.root_path sigue vacío
        state.collapsed_cards[2] = false;

        let out = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let plain = ui::strip_ansi(&out.lines.join("\n"));
        assert!(
            plain.contains("[high]"),
            "Estado debe renderizar thinking_level: {plain}"
        );
        assert!(
            plain.contains("Tareas")
                && plain.contains("✓1")
                && plain.contains("◉1")
                && plain.contains("○1"),
            "Estado debe renderizar resumen de todos: {plain}"
        );
        assert!(
            plain.contains("$ 7 cmds"),
            "Herramientas debe renderizar tool_bash cuando > 0: {plain}"
        );

        let open_bound = out
            .bounds
            .iter()
            .find(|b| b.id == "open_folder")
            .expect("Proyecto expandido debe exponer open_folder");
        assert_eq!(
            open_bound.action_path.as_deref(),
            Some(state.snapshot.project_dir.as_str()),
            "open_folder debe usar project_dir cuando tree.root_path está vacío"
        );

        // 3. F-05: visibilidad independiente de "tools" vs "mcp" y orden Herramientas -> MCP -> Stack
        let tools_pos = plain.find("Herramientas").unwrap();
        let mcp_pos = plain.find("MCP ·").unwrap();
        let stack_pos = plain.find("Stack · Ecosistema").unwrap();
        assert!(
            tools_pos < mcp_pos && mcp_pos < stack_pos,
            "El orden visual debe coincidir con las teclas 8 (Herramientas) -> 9 (MCP) -> e (Stack)"
        );

        state.toggle_card_visibility("tools");
        let out_tools_hidden = ui::render_screen_with_diff(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
        );
        let plain_hidden = ui::strip_ansi(&out_tools_hidden.lines.join("\n"));
        assert!(
            !plain_hidden.contains("Herramientas ·"),
            "Ocultar 'tools' debe ocultar Herramientas"
        );
        assert!(
            plain_hidden.contains("MCP ·"),
            "Ocultar 'tools' NO debe ocultar MCP"
        );
    }

    #[test]
    fn test_quota_error_cache_preservation_429_403_ttls_and_invalid_reset() {
        use hudr2::models::AccountQuota;
        use hudr2::quotas::{
            UNFETCHED_RESET, clear_quota_runtime_cache, format_relative_reset,
            hydrate_accounts_from_cache, is_fresh_within, needs_refresh, quota_cache_path_for,
            record_cached_quota_at, record_cached_quota_error_at,
        };
        use serde_json::json;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_quota_runtime_cache();

        assert_eq!(
            format_relative_reset("not-a-valid-rfc3339"),
            "?",
            "Un resetTime corrupto jamás debe fabricar '4h 30m'"
        );

        let tmp = tempfile::tempdir().unwrap();
        let cache_path = quota_cache_path_for(&tmp.path().join("hudr2.json"));
        let auth1 = tmp.path().join("cuenta01.json");
        let auth2 = tmp.path().join("cuenta02.json");
        std::fs::write(&auth1, r#"{"access_token":"tok1"}"#).unwrap();
        std::fs::write(&auth2, r#"{"access_token":"tok2"}"#).unwrap();

        let now = chrono::Utc::now().timestamp();
        let future_iso = (chrono::Utc::now() + chrono::Duration::hours(4)).to_rfc3339();

        // 1. cuenta01 tiene datos previos (94%), luego recibe HTTP 429: DataChanged no debe pisar el error
        let mut acc1 = AccountQuota {
            prefix: "cuenta01".to_string(),
            auth_file: auth1.to_string_lossy().to_string(),
            reset_5h: UNFETCHED_RESET.to_string(),
            reset_wk: UNFETCHED_RESET.to_string(),
            ..Default::default()
        };
        record_cached_quota_at(
            &mut acc1,
            &json!({
                "groups": [{
                    "displayName": "Gemini",
                    "buckets": [
                        {"window": "5h", "remainingFraction": 0.94, "resetTime": future_iso},
                        {"window": "weekly", "remainingFraction": 0.98, "resetTime": future_iso}
                    ]
                }]
            }),
            now - 600,
            Some(&cache_path),
        );
        record_cached_quota_error_at(
            &mut acc1,
            429,
            &json!({"error": {"status": "RESOURCE_EXHAUSTED"}}),
            now - 10,
            Some(&cache_path),
        );

        let mut hydrated = vec![AccountQuota {
            prefix: "cuenta01".to_string(),
            auth_file: auth1.to_string_lossy().to_string(),
            reset_5h: UNFETCHED_RESET.to_string(),
            reset_wk: UNFETCHED_RESET.to_string(),
            ..Default::default()
        }];
        hydrate_accounts_from_cache(&mut hydrated, Some(&cache_path));
        assert!(
            hydrated[0].has_error && hydrated[0].error_msg == "rate limited",
            "hydrate_accounts_from_cache no debe borrar un error 429 vigente con datos viejos"
        );
        assert!(
            !needs_refresh(&hydrated[0]),
            "429 reciente (<120s) no debe reintentarse en cada pulso"
        );
        assert!(!is_fresh_within(&hydrated[0], 600));

        // Al superar los 120s de TTL transitorio, 'r' debe volver a consultar cuenta01
        record_cached_quota_error_at(&mut acc1, 429, &json!({}), now - 125, Some(&cache_path));
        assert!(
            needs_refresh(&acc1),
            "429 con >=120s de antigüedad debe habilitar reintento selectivo"
        );

        // 2. cuenta02 recibe HTTP 403 (verificación requerida): sin cambiar mtime en disco, reintenta tras 300s
        let mut acc2 = AccountQuota {
            prefix: "cuenta02".to_string(),
            auth_file: auth2.to_string_lossy().to_string(),
            reset_5h: UNFETCHED_RESET.to_string(),
            reset_wk: UNFETCHED_RESET.to_string(),
            ..Default::default()
        };
        let err_403 = json!({
            "error": {
                "message": "Verify your account to continue",
                "details": [{"reason": "VALIDATION_REQUIRED"}]
            }
        });
        record_cached_quota_error_at(&mut acc2, 403, &err_403, now - 30, Some(&cache_path));
        assert_eq!(acc2.error_msg, "verif. requerida");
        assert!(
            !needs_refresh(&acc2),
            "403 reciente (<300s) sin cambio de mtime espera enfriamiento"
        );

        record_cached_quota_error_at(&mut acc2, 403, &err_403, now - 305, Some(&cache_path));
        assert!(
            needs_refresh(&acc2),
            "403 con >=300s debe permitir reintento en modo 'r' aunque el token no cambie de mtime"
        );

        // 3. Fallo de transporte/red (status 0) marca 'sin red'
        record_cached_quota_error_at(&mut acc2, 0, &json!(null), now - 5, None);
        assert!(acc2.has_error);
        assert_eq!(acc2.error_msg, "sin red");

        clear_quota_runtime_cache();
    }

    #[test]
    fn test_engram_wal_mtime_invalidation_resurrected_orphan_release_and_atomic_write() {
        use hudr2::models::AccountQuota;
        use rusqlite::Connection;
        use std::collections::HashSet;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();

        // 1. Escritura atómica (.{pid}.tmp + rename) sin residuos temporales
        let nested_cfg = tmp.path().join("cfg_sub").join("opencode.json");
        hudr2::paths::atomic_write_bytes(&nested_cfg, br#"{"ok":true}"#).unwrap();
        assert_eq!(
            std::fs::read_to_string(&nested_cfg).unwrap(),
            r#"{"ok":true}"#
        );
        let leftovers: Vec<_> = std::fs::read_dir(nested_cfg.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "No deben quedar archivos .tmp tras atomic_write_bytes"
        );

        // 2. Engram en modo WAL + preservación de mayúsculas/minúsculas del proyecto
        let engram_db = tmp.path().join("engram.db");
        {
            let conn = Connection::open(&engram_db).unwrap();
            let _: String = conn
                .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
                .unwrap();
            conn.execute_batch(
                "CREATE TABLE observations (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    project TEXT,
                    type TEXT,
                    content TEXT,
                    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                    deleted_at TEXT
                );
                CREATE TABLE sync_enrolled_projects (project TEXT PRIMARY KEY);
                INSERT INTO observations (project, type, content) VALUES ('MiProyectoMixto', 'discovery', 'obs 1');",
            )
            .unwrap();
        }

        let proj_dir = tmp.path().join("MiProyectoMixto");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let proj_dir_str = proj_dir.to_string_lossy().to_string();

        unsafe {
            std::env::set_var("ENGRAM_DB_PATH", &engram_db);
        }
        hudr2::engram::clear_engram_cache();

        let t1 = hudr2::engram::read_engram_telemetry(&proj_dir_str);
        assert!(t1.online);
        assert_eq!(t1.obs_count, 1);

        // Escribir en conexión WAL abierta sin hacer checkpoint sobre engram.db
        std::thread::sleep(std::time::Duration::from_millis(25));
        let wal_conn = Connection::open(&engram_db).unwrap();
        let _ = wal_conn.pragma_update(None, "wal_autocheckpoint", 0);
        wal_conn
            .execute(
                "INSERT INTO observations (project, type, content) VALUES ('MiProyectoMixto', 'decision', 'obs 2')",
                [],
            )
            .unwrap();

        let t2 = hudr2::engram::read_engram_telemetry(&proj_dir_str);
        assert_eq!(
            t2.obs_count, 2,
            "ENGRAM_CACHE debe invalidarse al cambiar engram.db-wal sin requerir clear_engram_cache"
        );
        drop(wal_conn);

        // 3. Cleanup: archivado de huérfanas resucitadas (time_updated > time_archived) y migración sin falsos positivos (.max(1))
        let oc_db = tmp.path().join("opencode.db");
        {
            let conn = Connection::open(&oc_db).unwrap();
            conn.execute_batch(
                "CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    directory TEXT,
                    title TEXT,
                    time_updated INTEGER,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT,
                    time_created INTEGER,
                    data TEXT
                );
                INSERT INTO message (id, session_id, time_created, data)
                    VALUES ('m1', 'ses_resurrected', 5000, '{\"agent\":\"sdd-orchestrator-cuenta4\",\"providerID\":\"cpamc\",\"modelID\":\"cuenta4/gemini-3.8-flash-high\"}');",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO session (id, directory, title, time_updated, time_archived)
                    VALUES ('ses_resurrected', ?1, 'Resucitada', 5000, 1000)",
                [&proj_dir_str],
            )
            .unwrap();
        }

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", &oc_db);
            std::env::set_var("ENGRAM_BIN", "off");
        }

        let accounts = vec![
            AccountQuota {
                prefix: "cuenta1".to_string(),
                rem_5h: 95,
                rem_wk: 95,
                reset_5h: "4h".to_string(),
                reset_wk: "6d".to_string(),
                ..Default::default()
            },
            AccountQuota {
                prefix: "cuenta4".to_string(),
                rem_5h: 5,
                rem_wk: 80,
                is_critical: true,
                reset_5h: "1h".to_string(),
                reset_wk: "5d".to_string(),
                ..Default::default()
            },
        ];

        let rel = hudr2::cleanup::release_inactive_sessions(
            &proj_dir_str,
            &accounts,
            Some("nonexistent_pane"),
            Some("nonexistent_tab"),
        );
        assert_eq!(
            rel.closed_count, 1,
            "release_inactive_sessions debe archivar huérfanas resucitadas (time_updated > time_archived): {}",
            rel.notice
        );
        assert_eq!(rel.released_prefixes, vec!["cuenta4".to_string()]);

        // Verificar en SQLite que time_archived fue actualizado por encima de time_updated (5000)
        {
            let conn = Connection::open(&oc_db).unwrap();
            let archived_ts: i64 = conn
                .query_row(
                    "SELECT time_archived FROM session WHERE id = 'ses_resurrected'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(archived_ts > 5000);
        }

        let mut active = HashSet::new();
        active.insert("cuenta4".to_string());
        let (migrated_zero, _) = hudr2::cleanup::migrate_critical_sessions_for_model(
            &proj_dir_str,
            &accounts,
            &active,
            "cpamc/cuenta4/gemini-3.8-flash-high",
        );
        assert_eq!(
            migrated_zero, 0,
            "Una sesión ya archivada no debe contarse como migrada"
        );

        unsafe {
            std::env::remove_var("ENGRAM_DB_PATH");
            std::env::remove_var("OPENCODE_DB_PATH");
            std::env::remove_var("ENGRAM_BIN");
        }
        hudr2::engram::clear_engram_cache();
    }

    #[test]
    fn test_zero_cpu_bounded_subprocesses_sensitive_hardening_and_cache_caps() {
        use hudr2::git::{is_sensitive_file, read_file_diff_preview};
        use hudr2::herdr::HerdrClient;
        use hudr2::paths::resolve_engram_binary;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Endurecimiento de is_sensitive_file y prevención de path traversal (..)
        assert!(is_sensitive_file("~/.ssh/id_ecdsa"));
        assert!(is_sensitive_file(".ssh/id_rsa"));
        assert!(is_sensitive_file("configs/.aws/credentials"));
        assert!(is_sensitive_file(".kube/config"));
        assert!(is_sensitive_file(".gnupg/trustdb.gpg"));
        assert!(is_sensitive_file("app.keystore"));
        assert!(is_sensitive_file("release.jks"));
        assert!(!is_sensitive_file("src/main.rs"));

        let tmp = tempfile::tempdir().unwrap();
        let repo_dir = tmp.path().join("repo");
        std::fs::create_dir_all(repo_dir.join(".git")).unwrap();
        let target_str = repo_dir.to_string_lossy().to_string();

        let traversal = read_file_diff_preview(&target_str, "../escaped_secret.txt");
        assert_eq!(traversal, vec!["[ruta inválida fuera del repositorio]"]);
        let abs_target = if cfg!(windows) {
            "C:/test.txt"
        } else {
            "/test.txt"
        };
        let absolute_escape = read_file_diff_preview(&target_str, abs_target);
        assert_eq!(
            absolute_escape,
            vec!["[ruta inválida fuera del repositorio]"]
        );

        // 2. Pure-Rust resolve_engram_binary vía PATH sin subprocesos
        let fake_bin_dir = tmp.path().join("fake_bin");
        std::fs::create_dir_all(&fake_bin_dir).unwrap();
        let fake_engram = if cfg!(target_os = "windows") {
            fake_bin_dir.join("engram.exe")
        } else {
            fake_bin_dir.join("engram")
        };
        std::fs::write(&fake_engram, b"mock-binary").unwrap();

        let old_path = std::env::var_os("PATH");
        unsafe {
            std::env::remove_var("ENGRAM_BIN");
            std::env::set_var("PATH", &fake_bin_dir);
        }
        let resolved = resolve_engram_binary();
        assert_eq!(resolved.as_ref(), Some(&fake_engram));

        // 3. HerdrClient: caché de binario disponible y timeout acotado
        hudr2::herdr::clear_herdr_binary_cache();
        // Cuando no existe herdr/telardev en PATH, get_panes debe retornar sin colgarse
        unsafe {
            std::env::set_var("PATH", &fake_bin_dir);
            std::env::set_var(
                "HERDR_SOCKET_PATH",
                tmp.path().join("missing-herdr-endpoint"),
            );
        }
        let started = std::time::Instant::now();
        let panes = HerdrClient::get_panes();
        assert!(panes.is_empty());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "get_panes must return within its bounded timeout"
        );
        unsafe {
            std::env::remove_var("HERDR_SOCKET_PATH");
            if let Some(prev) = old_path {
                std::env::set_var("PATH", prev);
            } else {
                std::env::remove_var("PATH");
            }
        }
    }

    #[test]
    fn test_adaptive_theming_and_herdr_config_sync() {
        use hudr2::theme::{
            HERDR_CATPPUCCIN, HERDR_DRACULA, LINEAR_STUDIO, active_theme, adopt_herdr_theme,
            find_theme, parse_herdr_theme_name, set_active_theme,
        };

        // 1. Simulación de config.toml de Herdr con diferentes temas adoptados directamente
        let toml_dracula = "[theme]\nname = \"dracula\"\n";
        assert_eq!(
            parse_herdr_theme_name(toml_dracula).as_deref(),
            Some("dracula")
        );
        assert_eq!(adopt_herdr_theme("dracula").id, "dracula");

        let toml_nord = "[theme]\nname = \"nord\"\n";
        assert_eq!(parse_herdr_theme_name(toml_nord).as_deref(), Some("nord"));
        assert_eq!(adopt_herdr_theme("nord").id, "nord");

        let toml_gruvbox_light = "[theme]\nname = 'gruvbox-light'\n";
        assert_eq!(
            parse_herdr_theme_name(toml_gruvbox_light).as_deref(),
            Some("gruvbox-light")
        );
        assert_eq!(adopt_herdr_theme("gruvbox-light").id, "gruvbox-light");

        let toml_catppuccin = "[theme]\nname = \"catppuccin\"\n";
        assert_eq!(
            parse_herdr_theme_name(toml_catppuccin).as_deref(),
            Some("catppuccin")
        );
        assert_eq!(adopt_herdr_theme("catppuccin").id, "catppuccin");

        // 2. Comprobar que find_theme resuelve los 5 nativos de HUDR2 y los 14 de Herdr
        // Nativos HUDR2:
        assert_eq!(find_theme("linear").unwrap().id, "linear");
        assert_eq!(find_theme("cyber").unwrap().id, "cyber");
        assert_eq!(find_theme("bauhaus").unwrap().id, "bauhaus");
        assert_eq!(find_theme("synthwave").unwrap().id, "synthwave");
        assert_eq!(find_theme("editorial").unwrap().id, "editorial");

        // Adoptados de Herdr:
        assert_eq!(find_theme("catppuccin").unwrap().id, "catppuccin");
        assert_eq!(
            find_theme("catppuccin-latte").unwrap().id,
            "catppuccin-latte"
        );
        assert_eq!(find_theme("terminal").unwrap().id, "terminal");
        assert_eq!(find_theme("tokyo-night").unwrap().id, "tokyo-night");
        assert_eq!(find_theme("tokyo-night-day").unwrap().id, "tokyo-night-day");
        assert_eq!(find_theme("dracula").unwrap().id, "dracula");
        assert_eq!(find_theme("nord").unwrap().id, "nord");
        assert_eq!(find_theme("gruvbox").unwrap().id, "gruvbox");
        assert_eq!(find_theme("gruvbox-light").unwrap().id, "gruvbox-light");
        assert_eq!(find_theme("one-dark").unwrap().id, "one-dark");
        assert_eq!(find_theme("one-light").unwrap().id, "one-light");
        assert_eq!(find_theme("solarized").unwrap().id, "solarized");
        assert_eq!(find_theme("solarized-light").unwrap().id, "solarized-light");
        assert_eq!(find_theme("gentleman").unwrap().id, "gentleman");

        // 3. Renderizado con tema adoptado de Herdr (Dracula)
        let state = hudr2::state::AppState::new();
        let out_dracula = ui::render_screen_with_diff_and_theme(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            &HERDR_DRACULA,
        );
        let dracula_raw = out_dracula.lines.join("\n");
        assert!(dracula_raw.contains(HERDR_DRACULA.border));
        assert!(dracula_raw.contains(HERDR_DRACULA.title_color));

        let out_catppuccin = ui::render_screen_with_diff_and_theme(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            &HERDR_CATPPUCCIN,
        );
        let catppuccin_raw = out_catppuccin.lines.join("\n");
        assert!(catppuccin_raw.contains(HERDR_CATPPUCCIN.border));
        assert!(catppuccin_raw.contains(HERDR_CATPPUCCIN.title_color));

        // 4. Conmutación dinámica del tema activo
        set_active_theme(&HERDR_DRACULA);
        assert_eq!(active_theme().id, "dracula");
        set_active_theme(&HERDR_CATPPUCCIN);
        assert_eq!(active_theme().id, "catppuccin");
        set_active_theme(&LINEAR_STUDIO);
        assert_eq!(active_theme().id, "linear");
    }

    #[tokio::test]
    async fn test_windows_ipc_timeout_and_silent_quota_notice_clear() {
        use hudr2::herdr::HerdrClient;
        use std::path::Path;

        let dummy_pipe = if cfg!(windows) {
            Path::new(r"\\.\pipe\hudr2_nonexistent_ipc_test")
        } else {
            Path::new("/tmp/hudr2_nonexistent_ipc.sock")
        };
        let res = HerdrClient::request_ipc_at(dummy_pipe, "pane.list", serde_json::json!({}));
        assert!(res.is_none());

        let app_state =
            std::sync::Arc::new(tokio::sync::RwLock::new(hudr2::state::AppState::new()));
        {
            let mut st = app_state.write().await;
            st.set_flash_notice(Some("+ Cuotas (2/9)".to_string()), 5000);
        }
        hudr2::app::force_refresh_with_notify(&app_state, false, false, None).await;
        {
            let st = app_state.read().await;
            assert_ne!(
                st.flash_notice.as_deref(),
                Some("+ Cuotas (2/9)"),
                "El aviso residual de cuotas debe limpiarse al finalizar el barrido silencioso"
            );
        }
    }

    #[test]
    fn test_ecosystem_hudr2_version_system_no_gs3_hud() {
        use hudr2::ecosystem::collect_ecosystem_telemetry;

        let tele = collect_ecosystem_telemetry();
        // Jamás debe existir gs3-hud en las herramientas del Stack
        assert!(
            !tele.tools.iter().any(|t| t.name == "gs3-hud"),
            "gs3-hud no debe buscarse ni listarse en el Stack"
        );

        // Debe existir hudr2 con versión compilada/global
        let hud = tele
            .tools
            .iter()
            .find(|t| t.name == "hudr2")
            .expect("hudr2 debe existir en la lista de herramientas de Stack");
        assert!(hud.is_installed);
        let ver = hud.version.as_deref().unwrap_or("");
        assert!(
            ver.starts_with('v'),
            "La versión de hudr2 debe comenzar con 'v', obtenido: {}",
            ver
        );
        let expected_min_ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        assert_eq!(
            ver, expected_min_ver,
            "La versión de hudr2 debe coincidir con CARGO_PKG_VERSION o la global detectada"
        );
    }

    #[test]
    fn test_hudr2_cli_version_flag_and_help() {
        let exe = env!("CARGO_BIN_EXE_hudr2");

        // 1. hudr2 --version
        let out_long = std::process::Command::new(exe)
            .arg("--version")
            .output()
            .expect("falló ejecución de hudr2 --version");
        assert!(out_long.status.success());
        let stdout_long = String::from_utf8_lossy(&out_long.stdout);
        let expected_ver = format!("hudr2 {}", env!("CARGO_PKG_VERSION"));
        assert!(
            stdout_long.contains(&expected_ver),
            "hudr2 --version debe imprimir '{}', obtenido: '{}'",
            expected_ver,
            stdout_long
        );

        // 2. hudr2 -v
        let out_short = std::process::Command::new(exe)
            .arg("-v")
            .output()
            .expect("falló ejecución de hudr2 -v");
        assert!(out_short.status.success());
        let stdout_short = String::from_utf8_lossy(&out_short.stdout);
        assert!(
            stdout_short.contains(&expected_ver),
            "hudr2 -v debe imprimir '{}', obtenido: '{}'",
            expected_ver,
            stdout_short
        );

        // 3. hudr2 --help incluye --version
        let out_help = std::process::Command::new(exe)
            .arg("--help")
            .output()
            .expect("falló ejecución de hudr2 --help");
        assert!(out_help.status.success());
        let stdout_help = String::from_utf8_lossy(&out_help.stdout);
        assert!(
            stdout_help.contains("-v, --version"),
            "hudr2 --help debe listar -v, --version"
        );
        assert!(
            stdout_help.contains("14 de Herdr"),
            "hudr2 --help debe reflejar los 14 temas adoptados de Herdr"
        );
    }

    #[test]
    fn test_ecosystem_upstream_version_indicator_and_badge() {
        use hudr2::models::{EcosystemTelemetry, ToolVersionInfo};

        let mut state = AppState::new();
        state.snapshot.ecosystem = EcosystemTelemetry {
            tools: vec![
                ToolVersionInfo {
                    name: "engram".to_string(),
                    version: Some("v3.6.2".to_string()),
                    is_installed: true,
                    upstream_version: Some("v3.7.0".to_string()),
                    update_available: true,
                    ..Default::default()
                },
                ToolVersionInfo {
                    name: "herdr".to_string(),
                    version: Some("v0.9.5".to_string()),
                    is_installed: true,
                    upstream_version: Some("v0.9.5".to_string()),
                    update_available: false,
                    ..Default::default()
                },
            ],
        };

        // 1. Con check_updates activado: muestra badge ↑1 en el header y ↑v3.7.0 en la fila
        let render_on = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let text_on = render_on.lines.join("\n");
        assert!(text_on.contains("Stack"));
        assert!(
            text_on.contains("\u{2191}1"),
            "Header debe contener aviso ↑1"
        );
        assert!(
            text_on.contains("\u{2191}v3.7.0"),
            "Fila de engram debe mostrar ↑v3.7.0"
        );
        assert!(
            !text_on.contains("\u{2191}v0.9.5"),
            "Fila de herdr no debe mostrar flecha"
        );

        // 2. Con check_updates desactivado: se ocultan los avisos de actualización
        state.toggle_check_updates();
        assert!(!state.check_updates);
        let render_off = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let text_off = render_off.lines.join("\n");
        assert!(
            !text_off.contains("\u{2191}1"),
            "Header no debe mostrar ↑1 cuando check_updates está apagado"
        );
        assert!(
            !text_off.contains("\u{2191}v3.7.0"),
            "Fila no debe mostrar ↑v3.7.0 cuando check_updates está apagado"
        );
    }

    #[test]
    fn test_check_updates_config_persistence_and_mouse_toggle() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");

        let mut st = AppState::with_config(Some(cfg_path.clone()), None);
        assert!(st.check_updates); // default true

        // Asegurar que la tarjeta personalizar (idx 12) esté expandida y renderizar
        if st.collapsed_cards[12] {
            st.toggle_card(12);
        }
        let render_out = ui::render_screen(&st.snapshot, &st.collapsed_cards, None, 48);
        st.card_bounds = render_out.bounds;

        let bound = st
            .card_bounds
            .iter()
            .find(|b| b.id == "toggle_check_updates")
            .expect("bound para toggle_check_updates debe existir");

        // Simular clic en la fila de toggle_check_updates
        let action = st.handle_mouse_click(bound.start_line, 0);
        assert!(matches!(
            action,
            Some(ClickAction::ToggleCheckUpdates(false))
        ));
        assert!(!st.check_updates);

        // Recargar en un nuevo AppState desde disco para verificar persistencia atómica
        let st2 = AppState::with_config(Some(cfg_path.clone()), None);
        assert!(
            !st2.check_updates,
            "El estado apagado de check_updates debe persistir en hudr2.json"
        );

        // Volver a activar con clic
        let mut st3 = AppState::with_config(Some(cfg_path.clone()), None);
        if st3.collapsed_cards[12] {
            st3.toggle_card(12);
        }
        let render_out2 = ui::render_screen(&st3.snapshot, &st3.collapsed_cards, None, 48);
        st3.card_bounds = render_out2.bounds;
        let bound2 = st3
            .card_bounds
            .iter()
            .find(|b| b.id == "toggle_check_updates")
            .expect("bound para toggle_check_updates debe existir");

        let action2 = st3.handle_mouse_click(bound2.start_line, 0);
        assert!(matches!(
            action2,
            Some(ClickAction::ToggleCheckUpdates(true))
        ));
        assert!(st3.check_updates);

        let st4 = AppState::with_config(Some(cfg_path), None);
        assert!(
            st4.check_updates,
            "El estado reactivado debe persistir en disco"
        );
    }

    #[test]
    fn test_sound_mode_config_persistence_and_mouse_cycle() {
        use hudr2::sound::SoundMode;

        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");

        let mut st = AppState::with_config(Some(cfg_path.clone()), None);
        assert_eq!(st.sound_mode, SoundMode::Bell); // default Bell

        // Asegurar tarjeta personalizar (idx 12) expandida y renderizar
        if st.collapsed_cards[12] {
            st.toggle_card(12);
        }
        let render_out = ui::render_screen(&st.snapshot, &st.collapsed_cards, None, 48);
        st.card_bounds = render_out.bounds;

        let click_line = st
            .card_bounds
            .iter()
            .find(|b| b.id == "cycle_sound_mode")
            .map(|b| b.start_line)
            .expect("bound para cycle_sound_mode debe existir en Personalizar");

        // Simular clic en la fila de cycle_sound_mode: Bell -> Native
        let action = st.handle_mouse_click(click_line, 0);
        assert!(matches!(
            action,
            Some(ClickAction::CycleSoundMode(SoundMode::Native))
        ));
        assert_eq!(st.sound_mode, SoundMode::Native);

        // Recargar en un nuevo AppState desde disco para verificar persistencia atómica
        let st2 = AppState::with_config(Some(cfg_path.clone()), None);
        assert_eq!(
            st2.sound_mode,
            SoundMode::Native,
            "El modo Native debe persistir en hudr2.json"
        );

        // Simular segundo clic: Native -> Off
        let action2 = st.handle_mouse_click(click_line, 0);
        assert!(matches!(
            action2,
            Some(ClickAction::CycleSoundMode(SoundMode::Off))
        ));
        assert_eq!(st.sound_mode, SoundMode::Off);

        let st3 = AppState::with_config(Some(cfg_path.clone()), None);
        assert_eq!(
            st3.sound_mode,
            SoundMode::Off,
            "El modo Off debe persistir en hudr2.json"
        );

        // Simular tercer clic: Off -> Bell
        let action3 = st.handle_mouse_click(click_line, 0);
        assert!(matches!(
            action3,
            Some(ClickAction::CycleSoundMode(SoundMode::Bell))
        ));
        assert_eq!(st.sound_mode, SoundMode::Bell);

        let st4 = AppState::with_config(Some(cfg_path), None);
        assert_eq!(
            st4.sound_mode,
            SoundMode::Bell,
            "El modo Bell debe persistir en hudr2.json"
        );
    }

    #[test]
    fn test_orchestrator_recently_finished_visual_transition() {
        use hudr2::models::{OrchestratorProfile, OrchestratorStatus};

        let mut st = AppState::new();
        let orch_name = "test-orch".to_string();

        // 1. Orquestador trabajando
        st.snapshot.orchestrators = vec![OrchestratorProfile {
            name: orch_name.clone(),
            display_name: orch_name.clone(),
            model: "claude-3-7-sonnet".to_string(),
            model_short: "claude-3-7".to_string(),
            prefix: Some("claude".to_string()),
            thinking: None,
            is_default: true,
            status: OrchestratorStatus::Working,
            is_critical: false,
            is_warning: false,
            rem_pct: 90,
            subagents: Vec::new(),
            recently_finished: false,
        }];
        st.update_orchestrator_alerts();

        // Verificar que el estado inicial en Working fue registrado
        assert_eq!(
            st.orch_trackers.get(&orch_name).unwrap().last_status,
            OrchestratorStatus::Working
        );

        // 2. Transición a Idle
        st.snapshot.orchestrators[0].status = OrchestratorStatus::Idle;
        st.update_orchestrator_alerts();

        // Verificar que recently_finished se encendió
        assert!(st.snapshot.orchestrators[0].recently_finished);

        // Renderizar y comprobar que el glifo '✓ finalizado' está presente en el render
        let out = ui::render_screen(&st.snapshot, &st.collapsed_cards, None, 48);
        let screen_text = out.lines.join("\n");
        assert!(
            screen_text.contains("finalizado"),
            "La pantalla debe contener '✓ finalizado' durante la ventana de confirmación visual"
        );
    }

    #[test]
    fn test_herdr_build_attach_cmd_line_call_operator_on_windows() {
        use hudr2::herdr::HerdrClient;
        use std::path::Path;

        let exe = Path::new("C:\\Users\\$demo\\O'Brien\\hudr2.exe");
        let cmd = HerdrClient::build_attach_cmd_line(
            exe,
            "D:\\projects\\$(Write-Output hacked)\\demo",
            Some("w1:p'1"),
            Some(Path::new("D:\\cfg's.json")),
        );

        #[cfg(target_os = "windows")]
        {
            assert!(cmd.starts_with("& 'C:\\Users\\$demo\\O''Brien\\hudr2.exe'"));
            assert!(cmd.contains("--cwd 'D:\\projects\\$(Write-Output hacked)\\demo'"));
            assert!(cmd.contains("--pane 'w1:p''1'"));
            assert!(cmd.contains("--config 'D:\\cfg''s.json'"));
        }
        #[cfg(not(target_os = "windows"))]
        {
            assert!(cmd.starts_with("\"C:\\Users\\$demo\\O'Brien\\hudr2.exe\""));
            assert!(cmd.contains("--cwd \"D:\\projects\\$(Write-Output hacked)\\demo\""));
            assert!(cmd.contains("--pane \"w1:p'1\""));
            assert!(cmd.contains("--config \"D:\\cfg's.json\""));
        }
    }

    #[test]
    fn test_herdr_split_pane_id_extraction_and_empty_output_handling() {
        use hudr2::herdr::HerdrClient;
        use serde_json::Value;

        // 1. Extracción de split_pane_id desde varios formatos válidos de Herdr
        let val1 = serde_json::json!({ "result": { "pane": { "pane_id": "w11:p2" } } });
        assert_eq!(
            HerdrClient::extract_split_pane_id(&val1).as_deref(),
            Some("w11:p2")
        );

        let val2 = serde_json::json!({ "pane": { "pane_id": "w11:p3" } });
        assert_eq!(
            HerdrClient::extract_split_pane_id(&val2).as_deref(),
            Some("w11:p3")
        );

        let val3 = serde_json::json!({ "pane_id": "w11:p4" });
        assert_eq!(
            HerdrClient::extract_split_pane_id(&val3).as_deref(),
            Some("w11:p4")
        );

        // 2. Value::Null no extrae id
        assert_eq!(HerdrClient::extract_split_pane_id(&Value::Null), None);
    }

    #[test]
    fn test_ecosystem_individual_update_buttons_and_click() {
        use hudr2::models::{EcosystemTelemetry, ToolVersionInfo};

        let mut state = AppState::new();
        state.snapshot.ecosystem = EcosystemTelemetry {
            tools: vec![
                ToolVersionInfo {
                    name: "pi".to_string(),
                    version: Some("v0.87.0".to_string()),
                    is_installed: true,
                    upstream_version: Some("v1.5.0".to_string()),
                    update_available: true,
                    ..Default::default()
                },
                ToolVersionInfo {
                    name: "herdr".to_string(),
                    version: Some("v0.9.5".to_string()),
                    is_installed: true,
                    upstream_version: Some("v0.9.5".to_string()),
                    update_available: false,
                    ..Default::default()
                },
            ],
        };

        // 1. Renderizado a 48 columnas: muestra el botón [actualizar] para la herramienta obsoleta
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        state.card_bounds = render_out.bounds;

        let rendered_text = render_out.lines.join("\n");
        assert!(rendered_text.contains("[actualizar]"));

        // Verificar que existe el bound para update_tool en "pi"
        let pi_bound = state
            .card_bounds
            .iter()
            .find(|b| b.id == "update_tool" && b.action_path.as_deref() == Some("pi"))
            .expect("bound para update_tool(pi) debe existir");

        // Simular clic en la fila de pi
        let action = state.handle_mouse_click(pi_bound.start_line, 0);
        assert_eq!(
            action,
            Some(ClickAction::UpdateTool("pi".to_string())),
            "Clic en la fila de pi debe emitir UpdateTool(\"pi\")"
        );

        // herdr no debe tener bound de actualización
        assert!(
            !state
                .card_bounds
                .iter()
                .any(|b| b.id == "update_tool" && b.action_path.as_deref() == Some("herdr")),
            "herdr no debe tener bound de actualización porque está al día"
        );

        // In-flight rows show stage and elapsed time, not estimated percentages.
        state.snapshot.ecosystem.tools[0].is_updating = true;
        state.snapshot.ecosystem.tools[0].update_progress =
            Some(hudr2::models::ToolUpdateProgress {
                percent: 45,
                stage: "descargando".to_string(),
                spinner_idx: 0,
                elapsed_secs: 2,
            });
        let render_updating = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        state.card_bounds = render_updating.bounds;

        let updating_text = render_updating.lines.join("\n");
        assert!(
            updating_text.contains("[| descargando 2s]"),
            "Show a portable spinner, stage and elapsed time"
        );
        assert!(
            !updating_text.contains("[\u{2191}]"),
            "An active update must not look retryable"
        );
        assert!(
            !state
                .card_bounds
                .iter()
                .any(|b| b.id == "update_tool" && b.action_path.as_deref() == Some("pi")),
            "pi no debe tener bound de actualización mientras se está actualizando"
        );

        // Wide rows retain the full stage.
        let render_updating_56 =
            ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 56);
        let text_56 = render_updating_56.lines.join("\n");
        assert!(text_56.contains("[| descargando 2s]"));
        assert!(!text_56.contains("[actualizando]"));

        // Narrow rows abbreviate the stage while retaining elapsed time.
        let render_updating_42 =
            ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 42);
        let text_42 = render_updating_42.lines.join("\n");
        assert!(text_42.contains("[| desc 2s]"));
        assert!(!text_42.contains("[\u{2191}]"));

        // Every animation frame must remain portable across terminal fonts.
        for (spinner_idx, expected) in [(0, '|'), (1, '/'), (2, '-'), (3, '\\')] {
            state.snapshot.ecosystem.tools[0]
                .update_progress
                .as_mut()
                .unwrap()
                .spinner_idx = spinner_idx;
            let frame = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48)
                .lines
                .join("\n");
            assert!(frame.contains(&format!("[{expected} descargando 2s]")));
        }

        // 4b. Estado completado (100%): monitor verde [+ 100%] + [completado]
        state.snapshot.ecosystem.tools[0].update_progress =
            Some(hudr2::models::ToolUpdateProgress {
                percent: 100,
                stage: "completado".to_string(),
                spinner_idx: 0,
                elapsed_secs: 4,
            });
        let render_done_56 = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 56);
        let text_done_56 = render_done_56.lines.join("\n");
        assert!(
            text_done_56.contains("[+ 100%]"),
            "Al 100% debe mostrar [+ 100%]"
        );
        assert!(
            text_done_56.contains("[completado]"),
            "En ancho 56 debe mostrar [completado]"
        );

        let render_done_42 = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 42);
        let text_done_42 = render_done_42.lines.join("\n");
        assert!(text_done_42.contains("[+ 100%]"));
        assert!(text_done_42.contains("[+]"));

        // 5. Ancho estrecho estándar (36 columnas): botón adaptativo compacto [↑]
        state.snapshot.ecosystem.tools[0].is_updating = false;
        state.snapshot.ecosystem.tools[0].update_progress = None;
        let render_narrow = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 36);
        let narrow_text = render_narrow.lines.join("\n");
        assert!(narrow_text.contains("[↑]"));

        // Ninguna línea debe superar el ancho especificado
        for line in &render_narrow.lines {
            let visible_w = ui::string_width(line);
            assert!(
                visible_w <= 36,
                "Línea excede ancho 36 (ancho real {}): {}",
                visible_w,
                line
            );
        }
    }

    #[test]
    fn test_stack_update_shows_stage_and_elapsed_without_invented_percentage() {
        use hudr2::models::{EcosystemTelemetry, ToolUpdateProgress, ToolVersionInfo};
        let mut state = AppState::new();
        state.snapshot.ecosystem = EcosystemTelemetry {
            tools: vec![ToolVersionInfo {
                name: "gentle-shell".to_string(),
                version: Some("v4.7.0".to_string()),
                is_installed: true,
                update_available: true,
                is_updating: true,
                update_progress: Some(ToolUpdateProgress {
                    percent: 0,
                    stage: "instalando".to_string(),
                    elapsed_secs: 32,
                    ..Default::default()
                }),
                ..Default::default()
            }],
        };
        for width in [36, 42, 48, 56] {
            let rendered = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, width);
            let row = rendered
                .lines
                .iter()
                .find(|line| line.contains("gentle-shell"))
                .unwrap();
            assert!(row.contains("32s"), "{row}");
            assert!(row.contains("inst"), "{row}");
            assert!(!row.contains('%'), "{row}");
            assert!(
                !rendered
                    .bounds
                    .iter()
                    .any(|bound| bound.id == "update_tool")
            );
            for line in rendered.lines {
                assert!(ui::string_width(&line) <= width, "{line}");
            }
        }
    }

    #[test]
    fn test_hudr2_assisted_update_notice_and_button() {
        use hudr2::ecosystem::{assisted_update_notice, update_cmd_for_tool};
        use hudr2::models::{EcosystemTelemetry, ToolVersionInfo};

        // 1. Invariantes del ecosistema para hudr2:
        // No tiene comando automático in-process (evita saturación y bloqueo os error 5 en Windows)
        assert!(update_cmd_for_tool("hudr2").is_none());
        let notice = assisted_update_notice("hudr2").expect("aviso asistido de hudr2 debe existir");
        assert!(notice.contains("cargo install --git"));

        // 2. Renderizado UI:
        let mut state = AppState::new();
        state.snapshot.ecosystem = EcosystemTelemetry {
            tools: vec![ToolVersionInfo {
                name: "hudr2".to_string(),
                version: Some("v0.1.0".to_string()),
                is_installed: true,
                upstream_version: Some("v0.2.0".to_string()),
                update_available: true,
                ..Default::default()
            }],
        };

        // Ancho estándar (48 columnas): muestra [asistido]
        let render_48 = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let text_48 = render_48.lines.join("\n");
        assert!(text_48.contains("[asistido]"));
        assert!(!text_48.contains("[actualizar]"));

        // Ancho estrecho (36 columnas): muestra [↑]
        let render_36 = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 36);
        let text_36 = render_36.lines.join("\n");
        assert!(text_36.contains("[↑]"));

        // 3. Verificación de bound de clic y acción UpdateTool("hudr2")
        state.card_bounds = render_48.bounds;
        let hudr2_bound = state
            .card_bounds
            .iter()
            .find(|b| b.id == "update_tool" && b.action_path.as_deref() == Some("hudr2"))
            .expect("bound para update_tool(hudr2) debe existir");

        let action = state.handle_mouse_click(hudr2_bound.start_line, 0);
        assert_eq!(
            action,
            Some(ClickAction::UpdateTool("hudr2".to_string())),
            "Clic en la fila de hudr2 debe emitir UpdateTool(\"hudr2\")"
        );
    }

    #[test]
    fn test_claude_api_key_accounts_discovery_and_ui_rendering() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            use hudr2::quotas::{
                discover_accounts_for, evaluate_account_for_model,
                fetch_quota_for_account_with_cache, is_api_key, is_fresh_within, needs_refresh,
                parse_api_key_accounts_from_opencode_json, parse_api_key_accounts_from_yaml,
            };

            // 1. Verificar parseo de config.yaml con cuentas de Claude
            let yaml_sample = r#"
api-keys:
    claude:
        - name: claude-1
          prefix: "tavoclaude"
          models:
            - name: "claude-sonnet-5-5"
            - name: "claude-opus-5-5"
          keys:
            - api-key: "sk-ant-sample-tavo"
        - name: claude-3
          prefix: "gianniclaude"
          keys:
            - api-key: "sk-ant-sample-gianni"
        - name: claude-4
          prefix: "clasclaude"
          keys:
            - api-key: "sk-ant-sample-clas"
"#;
            let accounts_yaml = parse_api_key_accounts_from_yaml(yaml_sample);
            assert_eq!(accounts_yaml.len(), 3);
            assert_eq!(
                accounts_yaml[0],
                ("tavoclaude".to_string(), "Claude".to_string())
            );
            assert_eq!(
                accounts_yaml[1],
                ("gianniclaude".to_string(), "Claude".to_string())
            );
            assert_eq!(
                accounts_yaml[2],
                ("clasclaude".to_string(), "Claude".to_string())
            );

            // 2. Verificar parseo de opencode.json models
            let opencode_json_sample = r#"{
            "providers": {
                "cliproxy": {
                    "models": {
                        "tavoclaude/claude-opus-5-5": {
                            "name": "Claude Opus 5.5 (high) [tavoclaude]"
                        },
                        "gianniclaude/claude-opus-5-5": {
                            "name": "Claude Opus 5.5 (high) [gianniclaude]"
                        }
                    }
                }
            }
        }"#;
            let accounts_opencode = parse_api_key_accounts_from_opencode_json(opencode_json_sample);
            assert_eq!(accounts_opencode.len(), 2);
            assert!(accounts_opencode.iter().any(|(p, _)| p == "tavoclaude"));
            assert!(accounts_opencode.iter().any(|(p, _)| p == "gianniclaude"));

            // 3. Crear entorno temporal con config.yaml y probar discover_accounts_for
            let tmp = tempfile::tempdir().unwrap();
            let cfg_path = tmp.path().join("config.yaml");
            let hudr2_cfg_path = tmp.path().join("hudr2.json");
            std::fs::write(&cfg_path, yaml_sample).unwrap();
            std::fs::write(&hudr2_cfg_path, "{}").unwrap();
            unsafe {
                std::env::set_var("CLIPROXY_CONFIG_PATH", cfg_path.to_str().unwrap());
                std::env::set_var("CLIPROXY_AUTHS_DIR", tmp.path().to_str().unwrap());
                std::env::set_var("HUDR2_CONFIG_PATH", hudr2_cfg_path.to_str().unwrap());
            }

            let mut discovered = Vec::new();
            discover_accounts_for(tmp.path().to_str().unwrap(), &mut discovered);

            unsafe {
                std::env::remove_var("CLIPROXY_CONFIG_PATH");
                std::env::remove_var("CLIPROXY_AUTHS_DIR");
            }

            assert_eq!(discovered.len(), 3);
            assert!(discovered.iter().any(|a| a.prefix == "tavoclaude"));
            assert!(discovered.iter().any(|a| a.prefix == "gianniclaude"));
            assert!(discovered.iter().any(|a| a.prefix == "clasclaude"));

            let tavo = discovered
                .iter()
                .find(|a| a.prefix == "tavoclaude")
                .unwrap();
            assert!(is_api_key(tavo));
            assert_eq!(tavo.reset_5h, "api-key");
            assert_eq!(tavo.reset_wk, "api-key");
            assert!(!needs_refresh(tavo));
            assert!(is_fresh_within(tavo, 600));

            // 4. Probar fetch_quota_for_account_with_cache (no debe fallar ni llamar HTTP)
            let mut tavo_clone = tavo.clone();
            let status = fetch_quota_for_account_with_cache(&mut tavo_clone, None).await;
            assert_eq!(status, 200);
            assert!(!tavo_clone.has_error);
            assert_eq!(tavo_clone.rem_5h, 100);

            // 5. Probar evaluación dinámica y semáforo de saldo para cuenta API Key
            let eff_claude = evaluate_account_for_model(tavo, "claude-opus-5-5");
            assert_eq!(eff_claude.family, "Claude");
            assert_eq!(eff_claude.rem_5h, 100);
            assert_eq!(eff_claude.reset_5h, "api-key");
            assert!(!eff_claude.is_critical);
            assert!(!eff_claude.is_warning);

            // Probar umbrales de advertencia (<= 20%) y crítico (<= 8%)
            let mut tavo_warning = tavo.clone();
            tavo_warning.rem_5h = 20;
            let eff_warn = evaluate_account_for_model(&tavo_warning, "claude-opus-5-5");
            assert!(!eff_warn.is_critical);
            assert!(eff_warn.is_warning);

            let mut tavo_critical = tavo.clone();
            tavo_critical.rem_5h = 8;
            let eff_crit = evaluate_account_for_model(&tavo_critical, "claude-opus-5-5");
            assert!(eff_crit.is_critical);
            assert!(!eff_crit.is_warning);

            // 6. Probar renderizado en UI sin saldo configurado (verdad de campo: $0.00 sesión y [definir saldo])
            let mut state = AppState::new();
            state.snapshot.accounts = discovered.clone();
            state.snapshot.agent_session.local_prefix = Some("clasclaude".to_string());
            state.snapshot.agent_session.model = "claude-opus-5-5".to_string();
            state.collapsed_cards[3] = false; // Integraciones expandida
            state.collapsed_cards[5] = false; // Cuota de Modelos expandida
            state.collapsed_cards[6] = false; // Saldos API expandida

            let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
            let screen = render_out.lines.join("\n");
            let clean_screen = ui::strip_ansi(&screen);

            assert!(clean_screen.contains("Integraciones · 3 cuentas"));
            assert!(clean_screen.contains("[api-key]"));
            assert!(clean_screen.contains("clasclaude"));
            assert!(!clean_screen.contains("> clasclaude"));
            assert!(clean_screen.contains("$0.00 sesión"));
            assert!(!clean_screen.contains("Wk:100%"));
            assert!(clean_screen.contains("Cuota de Modelos · clasclaude *"));
            assert!(clean_screen.contains("Claude API"));
            assert!(clean_screen.contains("Saldos API · 3 perfiles"));
            assert!(clean_screen.contains("[definir saldo]"));
            assert!(clean_screen.contains("Anthropic Console"));
            assert!(clean_screen.contains("[visitar ->]"));
            assert!(!clean_screen.contains("Claude Wk"));
            assert!(!clean_screen.contains("Claude 5h"));

            unsafe {
                std::env::remove_var("HUDR2_CONFIG_PATH");
            }

            // Verificar límites de clics interactivos para saldo y facturación oficial
            assert!(
                render_out
                    .bounds
                    .iter()
                    .any(|b| b.action_type == Some("edit_balance")
                        && b.action_path.as_deref() == Some("clasclaude"))
            );
            assert!(
                render_out
                    .bounds
                    .iter()
                    .any(|b| b.action_type == Some("open_billing_url")
                        && b.action_path.as_deref()
                            == Some("https://platform.claude.com/spending"))
            );
            assert!(render_out.bounds.iter().any(|b| b.id == "saldos"));

            // 7. Probar mapeo modular de URLs y etiquetas de facturación para diferentes proveedores
            use hudr2::quotas::cliproxy::{provider_billing_label, provider_billing_url};
            assert_eq!(
                provider_billing_url("claude"),
                "https://platform.claude.com/spending"
            );
            assert_eq!(provider_billing_label("claude"), "Anthropic Console");
            assert_eq!(
                provider_billing_url("anthropic"),
                "https://platform.claude.com/spending"
            );
            assert_eq!(provider_billing_label("anthropic"), "Anthropic Console");
            assert_eq!(
                provider_billing_url("deepseek"),
                "https://platform.deepseek.com/top_up"
            );
            assert_eq!(provider_billing_label("deepseek"), "DeepSeek Platform");
            assert_eq!(
                provider_billing_url("google"),
                "https://aistudio.google.com/"
            );
            assert_eq!(provider_billing_label("google"), "Google AI Studio");
            assert_eq!(
                provider_billing_url("gemini"),
                "https://aistudio.google.com/"
            );
            assert_eq!(provider_billing_label("gemini"), "Google AI Studio");
            assert_eq!(provider_billing_url("opencode"), "https://opencode.ai/zen");
            assert_eq!(provider_billing_label("opencode"), "OpenCode Zen");
            assert_eq!(
                provider_billing_url("kimi"),
                "https://platform.moonshot.cn/console/pay"
            );
            assert_eq!(provider_billing_label("kimi"), "Moonshot Platform");
            assert_eq!(
                provider_billing_url("codex"),
                "https://chatgpt.com/#settings/Subscription"
            );
            assert_eq!(provider_billing_label("codex"), "ChatGPT Subscription");
            assert_eq!(
                provider_billing_url("openai"),
                "https://platform.openai.com/settings/organization/billing/overview"
            );
            assert_eq!(provider_billing_label("openai"), "OpenAI Platform");
            assert_eq!(
                provider_billing_url("openrouter"),
                "https://openrouter.ai/credits"
            );
            assert_eq!(provider_billing_label("openrouter"), "OpenRouter Credits");
            assert_eq!(
                provider_billing_url("groq"),
                "https://console.groq.com/settings/billing"
            );
            assert_eq!(provider_billing_label("groq"), "Groq Console");

            // 8. Probar ciclo de vida de edición de saldo interactiva
            state.start_edit_balance("clasclaude");
            assert!(state.is_editing_balance);
            state.update_balance_input_buffer("50.00".to_string());
            let edit_render = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
            let edit_screen = ui::strip_ansi(&edit_render.lines.join("\n"));
            assert!(edit_screen.contains("clasclaude Saldo $: 50.00"));
            assert!(edit_screen.contains("[Enter|Esc]"));

            state.cancel_edit_balance();
            assert!(!state.is_editing_balance);
        });
    }

    #[test]
    fn test_turn_and_task_cost_metrics_in_contexto_and_cuota_de_modelos() {
        let mut state = AppState::new();
        state.collapsed_cards[1] = false; // Contexto expandido
        state.collapsed_cards[5] = false; // Cuota de Modelos expandida
        state.snapshot.agent_session.turn_count = 10;
        state.snapshot.agent_session.cost = 0.25;
        state.snapshot.agent_session.last_turn_cost = 0.035;
        state.snapshot.agent_session.context_limit = 200_000;
        state.snapshot.agent_session.active_turn_tokens = 30_000;

        assert_eq!(state.snapshot.agent_session.avg_turn_cost(), 0.025);

        // Renderizado a 48 columnas
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));

        // Verificaciones en Contexto
        assert!(screen.contains("10 turnos · prom: $0.025/req"));
        assert!(screen.contains("último: $0.035"));

        // Caso singular: 1 turno
        state.snapshot.agent_session.turn_count = 1;
        state.snapshot.agent_session.cost = 0.040;
        state.snapshot.agent_session.last_turn_cost = 0.040;
        let render_one = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let screen_one = ui::strip_ansi(&render_one.lines.join("\n"));
        assert!(screen_one.contains("1 turno · prom: $0.040/req"));
        assert!(screen_one.contains("último: $0.040"));
    }

    #[test]
    fn test_claude_api_key_balance_baseline_tracking() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let temp_dir = tempfile::tempdir().unwrap();
        let cfg_path = temp_dir.path().join("hudr2.json");

        // Guardamos un budget de 37.27 para "tavoclaude" con un costo base de 4.10 en la sesión "ses_test_1"
        hudr2::state::save_account_budget(
            &cfg_path,
            "tavoclaude",
            Some(37.27),
            4.10,
            Some("ses_test_1".to_string()),
        )
        .unwrap();

        unsafe {
            std::env::set_var("HUDR2_CONFIG_PATH", &cfg_path);
        }

        // Caso 1: En la misma sesión, el costo total acumulado es 4.19 (hubo una consulta de 0.09)
        // El costo desde que se definió es 4.19 - 4.10 = 0.09
        // El saldo remanente debe ser 37.27 - 0.09 = 37.18
        let (budget, rem_balance, rem_pct, cost_since_set) =
            hudr2::quotas::calculate_api_key_balance("tavoclaude", 4.19, Some("ses_test_1"));

        assert_eq!(budget, Some(37.27));
        assert!((rem_balance.unwrap() - 37.18).abs() < 1e-4);
        assert_eq!(rem_pct, 99); // 37.18 / 37.27 = 99.7% -> 99%
        assert!((cost_since_set - 0.09).abs() < 1e-4);

        // Caso 2: Sesión diferente
        let (_, rem_diff_session, _, cost_diff_session) =
            hudr2::quotas::calculate_api_key_balance("tavoclaude", 0.09, Some("ses_diff_2"));
        assert!((rem_diff_session.unwrap() - 37.18).abs() < 1e-4);
        assert!((cost_diff_session - 0.09).abs() < 1e-4);

        unsafe {
            std::env::remove_var("HUDR2_CONFIG_PATH");
        }
    }

    #[tokio::test]
    async fn test_codex_subscription_account_discovery_local_validation_and_ui_rendering() {
        use hudr2::opencode::extract_prefix;
        use hudr2::quotas::{
            UNFETCHED_RESET, apply_codex_quota_data, discover_accounts_for,
            hydrate_accounts_from_cache, is_api_key, is_codex_account,
        };

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let auths_dir = tmp.path().join("auths");
        std::fs::create_dir_all(&auths_dir).unwrap();

        // 1. Archivo con nombre largo generado por CLIProxy/CPAMC sin prefijo explícito
        let codex_json_content = r#"{
            "access_token": "mock_token_codex",
            "account_id": "2566d8ef-3667-4faf-8188-6b811237393d",
            "disabled": false,
            "email": "developer@example.com",
            "expired": "2030-11-21T01:05:38-03:00",
            "last_refresh": "2026-11-11T01:05:38-03:00",
            "plan_type": "plus",
            "type": "codex"
        }"#;
        let long_named_file = auths_dir.join("codex-6b6f7a00-developer@example.com-plus.json");
        std::fs::write(&long_named_file, codex_json_content).unwrap();

        // 2. Archivo con prefijo explícito (ej. tavocodex)
        let tavocodex_json_content = r#"{
            "access_token": "mock_token_tavo",
            "disabled": false,
            "email": "developer@example.com",
            "expired": "2030-11-21T01:05:38-03:00",
            "plan_type": "plus",
            "prefix": "tavocodex",
            "type": "codex"
        }"#;
        let tavo_file = auths_dir.join("tavocodex.json");
        std::fs::write(&tavo_file, tavocodex_json_content).unwrap();

        unsafe {
            std::env::set_var("CLIPROXY_AUTHS_DIR", auths_dir.to_str().unwrap());
        }

        let mut accounts = Vec::new();
        discover_accounts_for(tmp.path().to_str().unwrap(), &mut accounts);

        unsafe {
            std::env::remove_var("CLIPROXY_AUTHS_DIR");
        }
        drop(_guard);

        assert_eq!(accounts.len(), 2);
        let codex_acc = accounts
            .iter()
            .find(|a| a.prefix == "codex")
            .expect("debe normalizar prefijo a 'codex'")
            .clone();
        let tavo_acc = accounts
            .iter()
            .find(|a| a.prefix == "tavocodex")
            .expect("debe respetar prefijo explícito")
            .clone();

        assert!(is_codex_account(&codex_acc));
        assert!(!is_api_key(&codex_acc));
        assert_eq!(codex_acc.reset_5h, UNFETCHED_RESET);
        assert_eq!(codex_acc.reset_wk, UNFETCHED_RESET);
        assert_eq!(codex_acc.rem_5h, 0);
        assert_eq!(codex_acc.rem_wk, 0);
        assert!(!codex_acc.has_error);
        assert_eq!(codex_acc.pools.len(), 1);
        assert_eq!(codex_acc.pools[0].label, "Codex Plus");

        assert!(is_codex_account(&tavo_acc));
        assert!(!is_api_key(&tavo_acc));
        assert_eq!(tavo_acc.reset_5h, UNFETCHED_RESET);
        let unknown_health = hudr2::quotas::evaluate_account_for_model(&tavo_acc, "gpt-5.6-sol");
        assert!(!unknown_health.is_critical);
        assert!(!unknown_health.is_warning);

        // 3. Aplicar la respuesta real de Codex: una ventana semanal puede venir en primary_window.
        let mut codex_clone = codex_acc.clone();
        let usage = serde_json::json!({
            "plan_type": "plus",
            "rate_limit": {
                "primary_window": {
                    "used_percent": 91.0,
                    "limit_window_seconds": 604800,
                    "reset_at": 1800000000
                },
                "secondary_window": null
            }
        });
        assert!(apply_codex_quota_data(&mut codex_clone, &usage));
        assert!(!codex_clone.has_error);
        assert_eq!(codex_clone.rem_5h, 9);
        assert_eq!(codex_clone.rem_wk, 9);
        assert_eq!(codex_clone.pools.len(), 1);
        assert_eq!(codex_clone.pools[0].label, "Codex Plus Wk");
        assert_eq!(codex_clone.pools[0].percent, 9);

        let health = hudr2::quotas::evaluate_account_for_model(&codex_clone, "gpt-5.6-sol");
        assert!(health.is_critical, "9% semanal restante debe ser crítico");
        assert_eq!(health.rem_wk, 9);

        // 4. Probar que una entrada de error en caché no clobbee la cuenta válida
        hydrate_accounts_from_cache(&mut accounts, None);
        let codex_hydrated = accounts.iter().find(|a| a.prefix == "codex").unwrap();
        assert!(!codex_hydrated.has_error);

        // 5. Probar extract_prefix con agente y modelo de Codex
        let known_prefixes = vec![
            "agy".to_string(),
            "codex".to_string(),
            "tavocodex".to_string(),
        ];
        let pfx_agent = extract_prefix(
            "Gentle-Orchestrator-Codex",
            "cliproxy/gpt-5.6-sol",
            &known_prefixes,
        );
        assert_eq!(pfx_agent, Some("codex".to_string()));

        let pfx_model = extract_prefix(
            "orchestrator",
            "GPT-5.6 Sol (high) [codex]",
            &known_prefixes,
        );
        assert_eq!(pfx_model, Some("codex".to_string()));

        let pfx_tavo = extract_prefix(
            "Gentle-Orchestrator-Codex",
            "cliproxy/gpt-5.6-sol",
            &["tavocodex".to_string()],
        );
        assert_eq!(pfx_tavo, Some("tavocodex".to_string()));

        // 6. Probar renderizado en UI de Integraciones y Cuota de Modelos
        let mut state = AppState::new();
        state.collapsed_cards[3] = false; // Integraciones expandida
        state.collapsed_cards[5] = false; // Cuota de Modelos expandida
        state.snapshot.accounts = vec![codex_clone.clone()];
        state.snapshot.agent_session.local_prefix = Some("codex".to_string());
        state.snapshot.agent_session.cost = 0.45;
        state.snapshot.agent_session.model = "gpt-5.6-sol".to_string();

        let render = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let screen = ui::strip_ansi(&render.lines.join("\n"));

        assert!(screen.contains("codex"));
        assert!(screen.contains("9%"));
        assert!(!screen.contains("[expirado]"));
        assert!(!screen.contains("? codex"));
        assert!(screen.contains("Cuota de Modelos · codex *"));
        assert!(screen.contains("Codex Plus Wk"));
        assert!(screen.contains("cuota real"));
        // Codex es cuenta de suscripción mensual/semanal, NO debe renderizar la card Saldos API
        assert!(!screen.contains("Saldos API ·"));

        // 7. Sin respuesta remota válida, una flota configurada debe mostrar desconocido.
        let mut unknown_state = AppState::new();
        unknown_state.collapsed_cards[3] = false;
        unknown_state.collapsed_cards[4] = false;
        unknown_state.collapsed_cards[5] = false;
        unknown_state.snapshot.accounts = vec![codex_acc];
        unknown_state.snapshot.orchestrators = vec![hudr2::models::OrchestratorProfile {
            name: "fleet-codex".to_string(),
            display_name: "tavocodex".to_string(),
            model: "codex/gpt-5.6-sol".to_string(),
            model_short: "gpt-5.6-sol".to_string(),
            prefix: Some("codex".to_string()),
            status: hudr2::models::OrchestratorStatus::Working,
            ..Default::default()
        }];
        let unknown_render = ui::render_screen(
            &unknown_state.snapshot,
            &unknown_state.collapsed_cards,
            None,
            80,
        );
        let pools = unknown_render
            .bounds
            .iter()
            .find(|bound| bound.id == "pools")
            .unwrap();
        let unknown_screen =
            ui::strip_ansi(&unknown_render.lines[pools.start_line..=pools.end_line].join("\n"));
        assert!(unknown_screen.contains("?[sin consultar]"));
        assert!(!unknown_screen.contains("100%"));

        let integrations = unknown_render
            .bounds
            .iter()
            .find(|bound| bound.id == "integraciones")
            .unwrap();
        let integrations_screen = ui::strip_ansi(
            &unknown_render.lines[integrations.start_line..=integrations.end_line].join("\n"),
        );
        assert!(integrations_screen.contains("[sin consultar]"));
        assert!(!integrations_screen.contains("0%"));
        assert!(!integrations_screen.contains("AGOTÁNDOSE"));
    }

    #[test]
    fn test_integraciones_card_pure_inventory_monitor_no_active_session_tracking() {
        use hudr2::models::{AccountQuota, QuotaPool};
        use hudr2::state::AppState;

        let mut state = AppState::new();
        state.collapsed_cards[3] = false; // Integraciones expandida

        // 1. Tres integraciones: Antigravity, Codex y Claude API Key
        let agy = AccountQuota {
            prefix: "agy1".to_string(),
            auth_file: "auth_agy1.json".to_string(),
            rem_5h: 90,
            reset_5h: "4h 30m".to_string(),
            rem_wk: 85,
            reset_wk: "3d 10h".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![],
        };

        let codex = AccountQuota {
            prefix: "tavocodex".to_string(),
            auth_file: "tavocodex.json".to_string(),
            rem_5h: 100,
            reset_5h: "plus".to_string(),
            rem_wk: 100,
            reset_wk: "plus".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![
                QuotaPool {
                    label: "Codex Plus".to_string(),
                    percent: 100,
                    reset: "plus".to_string(),
                    pace: "$0.000".to_string(),
                },
                QuotaPool {
                    label: "Codex Saldo".to_string(),
                    percent: 100,
                    reset: "plus".to_string(),
                    pace: "$50.00".to_string(),
                },
            ],
        };

        let claude = AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            rem_5h: 100,
            reset_5h: "api-key".to_string(),
            rem_wk: 100,
            reset_wk: "api-key".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![
                QuotaPool {
                    label: "Claude API".to_string(),
                    percent: 100,
                    reset: "api-key".to_string(),
                    pace: "$0.000".to_string(),
                },
                QuotaPool {
                    label: "Claude Saldo".to_string(),
                    percent: 100,
                    reset: "api-key".to_string(),
                    pace: "$50.00".to_string(),
                },
            ],
        };

        state.snapshot.accounts = vec![agy, codex, claude];
        state.snapshot.agent_session.local_prefix = Some("tavoclaude".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("tavoclaude".to_string());
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("agy1".to_string());

        let render = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render.lines.join("\n"));

        // 2. Encabezado debe mostrar las 3 integraciones disponibles
        assert!(screen.contains("Integraciones · 3 cuentas"));

        // 3. Ver que están las tres cuentas listadas como inventario
        assert!(screen.contains("agy1"));
        assert!(screen.contains("tavocodex"));
        assert!(screen.contains("tavoclaude"));

        // 4. Integraciones NO debe tener '>' indicando cuenta activa local
        assert!(!screen.contains("> tavoclaude"));
        assert!(!screen.contains("> agy1"));

        // 5. Integraciones NO debe tener alertas de migración activa "(activa)"
        assert!(!screen.contains("(activa)"));
        assert!(!screen.contains("[presioná 'x' -> migrar"));
    }

    #[test]
    fn test_release_inactive_sessions_strict_cwd_containment_and_no_foreign_workspace_close() {
        use hudr2::models::AccountQuota;
        use rusqlite::Connection;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let temp_dir = tempfile::tempdir().unwrap();
        let oc_db = temp_dir.path().join("opencode.db");
        {
            let conn = Connection::open(&oc_db).unwrap();
            conn.execute_batch(
                "CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    directory TEXT,
                    title TEXT,
                    time_updated INTEGER,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT,
                    time_created INTEGER,
                    data TEXT
                );
                INSERT INTO session (id, directory, title, time_updated, time_archived)
                    VALUES ('ses_curr', 'D:/temp/curr_project', 'Current Ses', 5000, NULL);
                INSERT INTO session (id, directory, title, time_updated, time_archived)
                    VALUES ('ses_foreign', 'D:/temp/other_project', 'Foreign Ses', 5000, NULL);
                INSERT INTO message (id, session_id, time_created, data)
                    VALUES ('m_curr', 'ses_curr', 5000, '{\"agent\":\"orchestrator-cuenta1\",\"providerID\":\"cpamc\",\"modelID\":\"cuenta1/gemini-3.8-flash-high\"}');
                INSERT INTO message (id, session_id, time_created, data)
                    VALUES ('m_foreign', 'ses_foreign', 5000, '{\"agent\":\"orchestrator-cuenta2\",\"providerID\":\"cpamc\",\"modelID\":\"cuenta2/gemini-3.8-flash-high\"}');",
            )
            .unwrap();
        }

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", &oc_db);
            // ENGRAM_BIN establecido a un binario simulado para activar filtrado real de directorio
            std::env::set_var("ENGRAM_BIN", "mock_engram_binary");
        }

        let accounts = vec![
            AccountQuota {
                prefix: "cuenta1".to_string(),
                rem_5h: 90,
                rem_wk: 90,
                ..Default::default()
            },
            AccountQuota {
                prefix: "cuenta2".to_string(),
                rem_5h: 90,
                rem_wk: 90,
                ..Default::default()
            },
        ];

        // Ejecutar release en D:/temp/curr_project
        let rel = hudr2::cleanup::release_inactive_sessions(
            "D:/temp/curr_project",
            &accounts,
            Some("none_pane"),
            Some("none_tab"),
        );

        assert_eq!(
            rel.closed_count, 1,
            "Solo debe archivar la sesión del proyecto actual"
        );
        assert_eq!(rel.released_prefixes, vec!["cuenta1".to_string()]);

        // Verificar en SQLite que ses_foreign NO fue archivada (time_archived IS NULL)
        {
            let conn = Connection::open(&oc_db).unwrap();
            let foreign_archived: Option<i64> = conn
                .query_row(
                    "SELECT time_archived FROM session WHERE id = 'ses_foreign'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                foreign_archived.is_none(),
                "La sesión de otro proyecto/workspace jamás debe ser archivada ni cerrada"
            );

            let curr_archived: Option<i64> = conn
                .query_row(
                    "SELECT time_archived FROM session WHERE id = 'ses_curr'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                curr_archived.is_some(),
                "La sesión del proyecto actual en desuso sí debe ser archivada"
            );
        }

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
            std::env::remove_var("ENGRAM_BIN");
        }
    }

    #[test]
    fn test_read_capped_rejects_oversized_files_instead_of_truncating() {
        let tmp = tempfile::tempdir().unwrap();
        let small = tmp.path().join("small.json");
        let big = tmp.path().join("big.json");
        std::fs::write(&small, b"{\"a\":1}").unwrap();
        std::fs::write(&big, vec![b' '; 65]).unwrap();

        assert_eq!(hudr2::paths::read_capped(&small, 64).unwrap(), b"{\"a\":1}");
        let err = hudr2::paths::read_capped(&big, 64).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(
            hudr2::paths::read_capped(tmp.path().join("missing"), 64)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            hudr2::paths::read_config_string(&small).unwrap(),
            "{\"a\":1}"
        );
    }

    #[test]
    fn test_pi_tail_skips_oversized_line_and_recovers_on_next_line() {
        use hudr2::pi::{PI_MAX_LINE_BYTES, PiTail};

        let mut tail = PiTail::new();
        let junk = vec![b'x'; PI_MAX_LINE_BYTES / 2 + 1];
        tail.ingest(&junk, false);
        tail.ingest(&junk, false);
        assert!(
            tail.pending.is_empty(),
            "An oversized partial line must not stay buffered"
        );

        let model_line =
            b"{\"type\":\"model_change\",\"provider\":\"cpamc\",\"modelId\":\"gpt-6.1-sol\"}\n";
        let mut rest = junk.clone();
        rest.extend_from_slice(b"tail-of-junk\n");
        rest.extend_from_slice(model_line);
        tail.ingest(&rest, false);

        assert!(tail.pending.is_empty());
        assert_eq!(tail.session.model_short, "gpt-6.1-sol");
        assert_eq!(tail.offset, (junk.len() * 2 + rest.len()) as u64);
    }

    #[test]
    fn test_terminal_output_keeps_sgr_and_strips_untrusted_control_sequences() {
        let mut snap = TelemetrySnapshot::default();
        // Hostile branch name: OSC title change, screen clear, terminal reset, CR, BS, C1 CSI.
        snap.git.branch = "feat\x1b]0;pwned\x07\x1b[2J\x1bc\r\x08\u{9b}31m-x".to_string();
        let collapsed = [false; 13];
        let render = ui::render_screen(&snap, &collapsed, None, 48);
        let frame: String = render
            .lines
            .iter()
            .map(|l| ui::sanitize_terminal_line(l).into_owned())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            frame.contains("feat31m-x"),
            "Visible text must survive sanitization"
        );
        assert!(
            frame.contains("\x1b[38;2;"),
            "SGR styling must be preserved"
        );
        assert!(!frame.contains("\x1b]") && !frame.contains("\x1b[2J") && !frame.contains("\x1bc"));
        assert!(!frame.contains('\r') && !frame.contains('\x08') && !frame.contains('\u{9b}'));

        // Every remaining escape must be an SGR sequence (ESC [ digits/;/: m).
        let mut rest = frame.as_str();
        while let Some(pos) = rest.find('\x1b') {
            let seq = &rest[pos..];
            let end = seq.find('m').expect("escape must terminate with 'm'");
            assert!(
                seq[1..2] == *"["
                    && seq[2..end]
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == ';' || c == ':'),
                "Non-SGR escape leaked: {:?}",
                &seq[..end.min(16)]
            );
            rest = &seq[end + 1..];
        }

        // Plain text has no allocation and no change.
        assert!(matches!(
            ui::sanitize_terminal_line("plain"),
            std::borrow::Cow::Borrowed("plain")
        ));
    }

    #[test]
    fn test_release_inactive_sessions_never_archives_unowned_or_foreign_orphans() {
        use hudr2::models::AccountQuota;
        use rusqlite::Connection;

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let temp_dir = tempfile::tempdir().unwrap();
        let oc_db = temp_dir.path().join("opencode.db");
        {
            let conn = Connection::open(&oc_db).unwrap();
            conn.execute_batch(
                "CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    directory TEXT,
                    title TEXT,
                    time_updated INTEGER,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT,
                    time_created INTEGER,
                    data TEXT
                );
                INSERT INTO session (id, directory, title, time_updated, time_archived) VALUES
                    ('ses_own', 'D:/temp/my_proj', 'Own', 5000, NULL),
                    ('ses_own_variant', ' d:\\TEMP\\My_Proj\\ ', 'Own, other spelling', 5000, NULL),
                    ('ses_null_dir', NULL, 'No dir', 5000, NULL),
                    ('ses_empty_dir', '   ', 'Empty dir', 5000, NULL),
                    ('ses_mock_dir', 'D:/proj', 'Old mock dir', 5000, NULL),
                    ('ses_other', 'D:/temp/other_proj', 'Other', 5000, NULL);",
            )
            .unwrap();
        }

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", &oc_db);
            std::env::set_var("ENGRAM_BIN", "off");
        }

        let accounts = vec![AccountQuota {
            prefix: "cuenta1".to_string(),
            rem_5h: 90,
            rem_wk: 90,
            ..Default::default()
        }];

        // A cwd ending in "proj" used to trigger a test-only bypass in production code.
        let rel = hudr2::cleanup::release_inactive_sessions(
            "D:/temp/my_proj",
            &accounts,
            Some("none_pane"),
            Some("none_tab"),
        );

        let archived: Vec<String> = {
            let conn = Connection::open(&oc_db).unwrap();
            let mut stmt = conn
                .prepare("SELECT id FROM session WHERE time_archived IS NOT NULL ORDER BY id")
                .unwrap();
            stmt.query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .flatten()
                .collect()
        };

        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
            std::env::remove_var("ENGRAM_BIN");
        }

        assert_eq!(
            archived,
            vec!["ses_own".to_string(), "ses_own_variant".to_string()],
            "Only sessions owned by the current workspace may be archived, whatever the path spelling"
        );
        assert_eq!(rel.closed_count, 2);
    }

    #[test]
    fn test_orquestadores_card_discovery_sovereign_quota_and_status() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{AccountQuota, AgentSession, OrchestratorStatus};
        use hudr2::orchestrators::discover_orchestrators;
        use hudr2::state::{AppState, ClickAction};

        let tmp = tempfile::tempdir().unwrap();
        let target_dir = tmp.path().to_str().unwrap();

        // 1. Crear estructura de configuración para Gentle AI profiles.json
        let gentle_dir = tmp.path().join(".gentle-ai");
        std::fs::create_dir_all(&gentle_dir).unwrap();
        let profiles_json = serde_json::json!({
            "default": "fleet-codex",
            "profiles": {
                "fleet-codex": {
                    "orchestrator": {
                        "model": "gpt-5.6-sol",
                        "thinking": "high"
                    },
                    "agents": {
                        "researcher": {
                            "model": "google/gemini-2.5-pro"
                        }
                    }
                },
                "fleet-tavo": {
                    "orchestrator": {
                        "model": "tavoclaude/claude-opus-5-5"
                    },
                    "agents": {
                        "coder": {
                            "model": "google/gemini-2.5-flash"
                        }
                    }
                }
            }
        });
        let profiles_file = gentle_dir.join("profiles.json");
        std::fs::write(
            &profiles_file,
            serde_json::to_string_pretty(&profiles_json).unwrap(),
        )
        .unwrap();

        // 2. Crear opencode.json con un orquestador adicional
        let opencode_json = serde_json::json!({
            "agent": {
                "gentle-orchestrator": {
                    "model": "cliproxy/clasclaude/claude-opus-5-5",
                    "permission": {
                        "task": true
                    }
                }
            }
        });
        let opencode_file = tmp.path().join("opencode.json");
        std::fs::write(
            &opencode_file,
            serde_json::to_string_pretty(&opencode_json).unwrap(),
        )
        .unwrap();

        unsafe {
            std::env::set_var("GENTLE_AI_PROFILES_PATH", profiles_file.to_str().unwrap());
            std::env::set_var("OPENCODE_CONFIG_PATH", opencode_file.to_str().unwrap());
        }

        // 3. Cuentas: tavocodex saludable (100%), tavoclaude CRÍTICA (0%), y clasclaude (80%)
        let codex_acc = AccountQuota {
            prefix: "tavocodex".to_string(),
            auth_file: "tavocodex.json".to_string(),
            rem_5h: 100,
            reset_5h: "plus".to_string(),
            rem_wk: 100,
            reset_wk: "plus".to_string(),
            ..Default::default()
        };
        let claude_acc = AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            rem_5h: 0,
            reset_5h: "1h 10m".to_string(),
            rem_wk: 0,
            reset_wk: "1d 2h".to_string(),
            is_critical: true,
            ..Default::default()
        };
        let clas_acc = AccountQuota {
            prefix: "clasclaude".to_string(),
            auth_file: "config.yaml#clasclaude".to_string(),
            rem_5h: 80,
            reset_5h: "3h 00m".to_string(),
            rem_wk: 80,
            reset_wk: "4d 10h".to_string(),
            ..Default::default()
        };

        let accounts = vec![codex_acc, claude_acc, clas_acc];

        // Sesión activa ejecutando fleet-tavo en estado working
        let active_session = AgentSession {
            agent: "fleet-tavo".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("tavoclaude".to_string()),
            model_short: "claude-opus-5-5".to_string(),
            model: "tavoclaude/claude-opus-5-5".to_string(),
            ..Default::default()
        };

        let panes = vec![];

        let discovered = discover_orchestrators(target_dir, &accounts, &active_session, &panes);
        assert!(discovered.len() >= 3);

        // fleet-tavo está Working y con cuota crítica (0%) pues su modelo de orquestador usa tavoclaude
        let tavo = discovered
            .iter()
            .find(|o| o.name == "fleet-tavo")
            .expect("fleet-tavo debe existir");
        assert_eq!(tavo.status, OrchestratorStatus::Working);
        assert!(
            tavo.is_critical,
            "La cuota del orquestador debe reflejar la del modelo principal tavoclaude (0%)"
        );
        assert_eq!(tavo.rem_pct, 0);

        // fleet-codex está Offline (no hay sesión ni pane activo para él) y saludable (100%)
        let codex = discovered
            .iter()
            .find(|o| o.name == "fleet-codex")
            .expect("fleet-codex debe existir");
        assert_eq!(codex.status, OrchestratorStatus::Offline);
        assert!(!codex.is_critical);
        assert_eq!(codex.thinking.as_deref(), Some("high"));
        assert!(codex.is_default);

        // gentle-orchestrator está Offline y saludable (80%)
        let gentle = discovered
            .iter()
            .find(|o| o.name == "gentle-orchestrator")
            .expect("gentle-orchestrator debe existir");
        assert_eq!(gentle.status, OrchestratorStatus::Offline);
        assert_eq!(gentle.rem_pct, 80);

        // 4. Renderizado en AppState con Orquestadores expandido (card index 4)
        let mut state = AppState::new();
        state.collapsed_cards[4] = false; // Expandir Orquestadores
        state.snapshot.orchestrators = discovered;

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));

        assert!(screen.contains("Orquestadores"));
        assert!(screen.contains("tavoclaude"));
        assert!(screen.contains("tavocodex"));
        assert!(screen.contains("clasclaude"));
        assert!(screen.contains("apagado"));
        assert!(screen.contains("[CUOTA CR\u{00cd}TICA]"));
        assert!(screen.contains("! CR\u{00cd}TICO: fleet-tavo [x -> migrar]"));

        // En ancho amplio (80 cols), debe mostrar el banner extendido con la sugerencia de migración
        let render_wide = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 80);
        let screen_wide = ui::strip_ansi(&render_wide.lines.join("\n"));
        assert!(screen_wide.contains(
            "! CR\u{00cd}TICO: fleet-tavo (activo) [presion\u{00e1} 'x' -> migrar a fleet-codex]"
        ));

        // 5. Interacción del mouse: clic en el header de Orquestadores (card 4)
        state.card_bounds = render_out.bounds;
        let orch_bound = state
            .card_bounds
            .iter()
            .find(|b| b.id == "orquestadores")
            .expect("bound de la card orquestadores debe existir");

        let click = state.handle_mouse_click(orch_bound.start_line, 0);
        assert_eq!(click, Some(ClickAction::ToggledCard(4)));
        assert!(state.collapsed_cards[4]);

        unsafe {
            std::env::remove_var("GENTLE_AI_PROFILES_PATH");
            std::env::remove_var("OPENCODE_CONFIG_PATH");
        }
    }

    #[test]
    fn test_cuota_de_modelos_orchestrator_fleet_breakdown() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{
            AccountQuota, OrchestratorProfile, OrchestratorStatus, SubAgentProfile,
        };
        use hudr2::state::{AppState, ClickAction};

        let mut state = AppState::new();
        state.collapsed_cards[5] = false; // Expandir Cuota de Modelos

        // 1. Configurar un perfil de orquestador activo con subagentes
        let orch = OrchestratorProfile {
            name: "fleet-tavo".to_string(),
            display_name: "tavoclaude".to_string(),
            model: "tavoclaude/claude-opus-5-5".to_string(),
            model_short: "claude-opus-5-5".to_string(),
            prefix: Some("tavoclaude".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![
                SubAgentProfile {
                    role: "gentle-ai-worker".to_string(),
                    model: "agy2/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash-high".to_string(),
                    prefix: Some("agy2".to_string()),
                    thinking: Some("high".to_string()),
                },
                SubAgentProfile {
                    role: "jd-fix-agent".to_string(),
                    model: "agy2/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash-high".to_string(),
                    prefix: Some("agy2".to_string()),
                    thinking: Some("high".to_string()),
                },
                SubAgentProfile {
                    role: "gentle-ai-explore".to_string(),
                    model: "agy/gemini-3.8-flash-medium".to_string(),
                    model_short: "gemini-3.8-flash-medium".to_string(),
                    prefix: Some("agy".to_string()),
                    thinking: Some("medium".to_string()),
                },
                SubAgentProfile {
                    role: "review-risk".to_string(),
                    model: "agy3/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash-high".to_string(),
                    prefix: Some("agy3".to_string()),
                    thinking: Some("high".to_string()),
                },
            ],
            ..Default::default()
        };

        state.snapshot.orchestrators = vec![orch];

        // 2. Configurar cuentas de Integraciones
        let claude_acc = AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            rem_5h: 100,
            reset_5h: "api-key".to_string(),
            rem_wk: 100,
            reset_wk: "api-key".to_string(),
            ..Default::default()
        };
        let agy2_acc = AccountQuota {
            prefix: "agy2".to_string(),
            auth_file: "auth_agy2.json".to_string(),
            rem_5h: 95,
            reset_5h: "4h 20m".to_string(),
            rem_wk: 90,
            reset_wk: "3d 12h".to_string(),
            ..Default::default()
        };
        let agy_acc = AccountQuota {
            prefix: "agy".to_string(),
            auth_file: "auth_agy.json".to_string(),
            rem_5h: 80,
            reset_5h: "2h 10m".to_string(),
            rem_wk: 85,
            reset_wk: "2d 08h".to_string(),
            ..Default::default()
        };
        let agy3_acc = AccountQuota {
            prefix: "agy3".to_string(),
            auth_file: "auth_agy3.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 50m".to_string(),
            rem_wk: 98,
            reset_wk: "5d 00h".to_string(),
            ..Default::default()
        };

        state.snapshot.accounts = vec![claude_acc, agy2_acc, agy_acc, agy3_acc];

        // 3. Estado de sesión activa:
        // Orquestador está en working
        state.snapshot.agent_session.agent = "fleet-tavo".to_string();
        state.snapshot.agent_session.agent_status = "working".to_string();
        state.snapshot.agent_session.local_prefix = Some("tavoclaude".to_string());
        state.snapshot.agent_session.model_short = "claude-opus-5-5".to_string();

        // Explore (agy) ya trabajó en esta sesión y ahora está pasivo
        state
            .snapshot
            .agent_session
            .all_active_prefixes
            .insert("agy".to_string());

        // 4. Renderizado y verificación
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));
        let raw = render_out.lines.join("\n");

        // Header contiene el nombre del orquestador activo
        assert!(screen.contains("Cuota de Modelos · tavoclaude *"));

        // Orquestador activo tiene '>'
        assert!(screen.contains("> orch"));
        assert!(screen.contains("tavoclaude"));

        // Subagente pasivo (explore/agy) tiene '●' en color púrpura/MAGENTA
        assert!(raw.contains(hudr2::config::MAGENTA));
        assert!(screen.contains("● explore"));
        assert!(screen.contains("agy"));
        assert!(screen.contains("80%"));

        // Subagentes inactivos individuales: worker (agy2), fix (agy2), rev-4r (agy3) tienen '○' en gris
        assert!(screen.contains("○ worker"));
        assert!(screen.contains("○ fix"));
        assert!(screen.contains("agy2"));
        assert!(screen.contains("95%"));

        assert!(screen.contains("○ rev-4r"));
        assert!(screen.contains("agy3"));
        assert!(screen.contains("100%"));

        // 5. Clic para colapsar Cuota de Modelos (card index 5)
        state.card_bounds = render_out.bounds;
        let pools_bound = state
            .card_bounds
            .iter()
            .find(|b| b.id == "pools")
            .expect("bound de la card pools debe existir");

        let click = state.handle_mouse_click(pools_bound.start_line, 0);
        assert_eq!(click, Some(ClickAction::ToggledCard(5)));
        assert!(state.collapsed_cards[5]);
    }

    #[test]
    fn test_orchestrators_subagent_disambiguation_and_profile_isolation() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{
            AccountQuota, AgentSession, OrchestratorProfile, OrchestratorStatus, SubAgentProfile,
        };
        use hudr2::state::AppState;

        let mut state = AppState::new();
        state.collapsed_cards[4] = false; // Orquestadores
        state.collapsed_cards[5] = false; // Cuota de Modelos

        // Configuración de 3 orquestadores:
        // 1. fleet-tavo: worker (agy2) y fix (agy2) comparten modelo y prefijo
        let orch_tavo = OrchestratorProfile {
            name: "fleet-tavo".to_string(),
            model: "tavoclaude/claude-opus-5-5".to_string(),
            model_short: "claude-opus-5-5".to_string(),
            prefix: Some("tavoclaude".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![
                SubAgentProfile {
                    role: "worker".to_string(),
                    model: "agy2/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash-high".to_string(),
                    prefix: Some("agy2".to_string()),
                    thinking: Some("high".to_string()),
                },
                SubAgentProfile {
                    role: "fix".to_string(),
                    model: "agy2/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash-high".to_string(),
                    prefix: Some("agy2".to_string()),
                    thinking: Some("high".to_string()),
                },
            ],
            ..Default::default()
        };

        // 2. fleet-codex: worker asignado también a agy2
        let orch_codex = OrchestratorProfile {
            name: "fleet-codex".to_string(),
            model: "tavocodex/gpt-5.6-sol".to_string(),
            model_short: "gpt-5.6-sol".to_string(),
            prefix: Some("tavocodex".to_string()),
            status: OrchestratorStatus::Offline,
            subagents: vec![SubAgentProfile {
                role: "worker".to_string(),
                model: "agy2/gemini-3.8-flash-high".to_string(),
                model_short: "gemini-3.8-flash-high".to_string(),
                prefix: Some("agy2".to_string()),
                thinking: Some("high".to_string()),
            }],
            ..Default::default()
        };

        // 3. fleet-gianni: agy2 asignado a 'verify' en vez de 'worker', y worker a claude
        let orch_gianni = OrchestratorProfile {
            name: "fleet-gianni".to_string(),
            model: "gianniclaude/claude-opus-5-5".to_string(),
            model_short: "claude-opus-5-5".to_string(),
            prefix: Some("gianniclaude".to_string()),
            status: OrchestratorStatus::Offline,
            subagents: vec![
                SubAgentProfile {
                    role: "verify".to_string(),
                    model: "agy2/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash-high".to_string(),
                    prefix: Some("agy2".to_string()),
                    thinking: Some("medium".to_string()),
                },
                SubAgentProfile {
                    role: "worker".to_string(),
                    model: "gianniclaude/claude-sonnet-5-5".to_string(),
                    model_short: "claude-sonnet-5-5".to_string(),
                    prefix: Some("gianniclaude".to_string()),
                    thinking: Some("high".to_string()),
                },
            ],
            ..Default::default()
        };

        state.snapshot.orchestrators = vec![orch_tavo, orch_codex, orch_gianni];

        let acc_agy2 = AccountQuota {
            prefix: "agy2".to_string(),
            auth_file: "auth_agy2.json".to_string(),
            rem_5h: 88,
            reset_5h: "3h 40m".to_string(),
            rem_wk: 92,
            reset_wk: "4d 10h".to_string(),
            ..Default::default()
        };
        let acc_claude = AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            rem_5h: 100,
            reset_5h: "api-key".to_string(),
            rem_wk: 100,
            reset_wk: "api-key".to_string(),
            ..Default::default()
        };
        state.snapshot.accounts = vec![acc_agy2, acc_claude];

        // CASO 1: En fleet-tavo está trabajando 'worker' (agy2)
        state.snapshot.agent_session = AgentSession {
            agent: "worker".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("agy2".to_string()),
            model_short: "gemini-3.8-flash-high".to_string(),
            model: "agy2/gemini-3.8-flash-high".to_string(),
            ..Default::default()
        };

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));

        // Cuota de Modelos está contextualizada en fleet-tavo (Working)
        assert!(screen.contains("Cuota de Modelos · fleet-tavo *"));

        // 'worker' debe estar activo con '>'
        assert!(screen.contains("> worker"));

        // 'fix' (a pesar de compartir agy2 y el mismo modelo) DEBE permanecer inactivo con '○'
        assert!(screen.contains("○ fix"));
        assert!(!screen.contains("> fix"));

        // CASO 2: En fleet-gianni está activo 'verify' (agy2)
        state.snapshot.orchestrators[0].status = OrchestratorStatus::Offline;
        state.snapshot.orchestrators[2].status = OrchestratorStatus::Working;
        state.snapshot.agent_session.agent = "verify".to_string();

        let render_gianni = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen_gianni = ui::strip_ansi(&render_gianni.lines.join("\n"));

        // Cuota de Modelos ahora está en fleet-gianni
        assert!(screen_gianni.contains("Cuota de Modelos · fleet-gianni *"));

        // 'verify' debe tener '>'
        assert!(screen_gianni.contains("> verify"));

        // 'worker' de fleet-gianni (que usa claude) no debe activarse
        assert!(screen_gianni.contains("○ worker"));
        assert!(!screen_gianni.contains("> worker"));
    }

    #[test]
    fn test_orchestrators_profile_subagent_deduplication_and_long_role_truncation() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{AccountQuota, AgentSession, OrchestratorStatus};
        use hudr2::orchestrators::discover_orchestrators;
        use hudr2::state::AppState;

        let tmp = tempfile::tempdir().unwrap();
        let gentle_dir = tmp.path().join(".gentle-ai");
        std::fs::create_dir_all(&gentle_dir).unwrap();

        // profiles.json con subagente duplicado deliberadamente en "agents" y en raíz del perfil
        let profiles_json = serde_json::json!({
            "default": "fleet-dup",
            "profiles": {
                "fleet-dup": {
                    "orchestrator": {
                        "model": "tavoclaude/claude-opus-5-5"
                    },
                    "agents": {
                        "worker": {
                            "model": "agy2/gemini-3.8-flash-high"
                        },
                        "very-long-specialized-coordinator-agent": {
                            "model": "agy3/gemini-3.8-flash-medium"
                        }
                    },
                    "worker": {
                        "model": "agy2/gemini-3.8-flash-high"
                    }
                }
            }
        });

        let profiles_file = gentle_dir.join("profiles.json");
        std::fs::write(
            &profiles_file,
            serde_json::to_string(&profiles_json).unwrap(),
        )
        .unwrap();

        unsafe {
            std::env::set_var("GENTLE_AI_PROFILES_PATH", profiles_file.to_str().unwrap());
        }

        let acc_agy2 = AccountQuota {
            prefix: "agy2".to_string(),
            auth_file: "auth_agy2.json".to_string(),
            rem_5h: 90,
            reset_5h: "4h 00m".to_string(),
            rem_wk: 95,
            reset_wk: "5d 00h".to_string(),
            ..Default::default()
        };
        let accounts = vec![acc_agy2];
        let session = AgentSession::default();
        let panes = vec![];

        let discovered =
            discover_orchestrators(tmp.path().to_str().unwrap(), &accounts, &session, &panes);
        let dup_orch = discovered
            .iter()
            .find(|o| o.name == "fleet-dup")
            .expect("fleet-dup debe existir");

        // Verificación 1: Deduplicación defensiva
        // 'worker' solo debe existir 1 vez en subagents a pesar de estar repetido en el JSON
        let worker_count = dup_orch
            .subagents
            .iter()
            .filter(|s| s.role == "worker")
            .count();
        assert_eq!(
            worker_count, 1,
            "worker no debe aparecer duplicado en la flota de subagentes"
        );

        // Verificación 2: Truncado inteligente y seguro de roles largos en terminal angosta (38 columnas)
        let mut state = AppState::new();
        state.collapsed_cards[5] = false;
        let mut active_orch = dup_orch.clone();
        active_orch.status = OrchestratorStatus::Working;
        state.snapshot.orchestrators = vec![active_orch];
        state.snapshot.accounts = accounts;

        let render_narrow = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 38);
        let pools_bound = render_narrow
            .bounds
            .iter()
            .find(|b| b.id == "pools")
            .expect("bound de la card pools debe existir");

        for line in &render_narrow.lines[pools_bound.start_line..=pools_bound.end_line] {
            let stripped = ui::strip_ansi(line);
            let w = ui::string_width(&stripped);
            assert_eq!(
                w, 38,
                "Cada fila de la card pools debe medir exactamente 38 caracteres sin desbordar"
            );
        }

        unsafe {
            std::env::remove_var("GENTLE_AI_PROFILES_PATH");
        }
    }

    #[test]
    fn test_gentle_orchestrator_agents_use_short_names_and_merge_with_fleet_profiles() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{AccountQuota, AgentSession};
        use hudr2::orchestrators::discover_orchestrators;

        let tmp = tempfile::tempdir().unwrap();

        let profiles_json = serde_json::json!({
            "profiles": {
                "fleet-zengem": {
                    "orchestrator": { "model": "cliproxy/agy/gemini-3.8-flash" }
                }
            }
        });
        let profiles_file = tmp.path().join("profiles.json");
        std::fs::write(
            &profiles_file,
            serde_json::to_string(&profiles_json).unwrap(),
        )
        .unwrap();

        let opencode_json = serde_json::json!({
            "agent": {
                "gentle-orchestrator-zengem": {
                    "mode": "primary",
                    "model": "cliproxy/agy/gemini-3.8-flash"
                },
                "gentle-orchestrator-agy2": {
                    "mode": "primary",
                    "model": "cliproxy/agy2/gemini-3.8-flash"
                },
                "gentle-orchestrator-codex": {
                    "mode": "primary",
                    "model": "cliproxy/tavocodex/gpt-5.6-sol"
                }
            }
        });
        let opencode_file = tmp.path().join("opencode.json");
        std::fs::write(
            &opencode_file,
            serde_json::to_string(&opencode_json).unwrap(),
        )
        .unwrap();

        unsafe {
            std::env::set_var("OPENCODE_CONFIG_PATH", opencode_file.to_str().unwrap());
            std::env::set_var("GENTLE_AI_PROFILES_PATH", profiles_file.to_str().unwrap());
        }

        let accounts = vec![AccountQuota {
            prefix: "agy2".to_string(),
            auth_file: "agy2.json".to_string(),
            ..Default::default()
        }];
        let discovered = discover_orchestrators(
            tmp.path().to_str().unwrap(),
            &accounts,
            &AgentSession::default(),
            &[],
        );

        unsafe {
            std::env::remove_var("OPENCODE_CONFIG_PATH");
            std::env::remove_var("GENTLE_AI_PROFILES_PATH");
        }

        let mut names: Vec<&str> = discovered.iter().map(|o| o.display_name()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["agy2", "tavocodex", "zengem"],
            "gentle-orchestrator-<x> must display as <x> and merge with fleet-<x>"
        );
        let agy2 = discovered
            .iter()
            .find(|o| o.display_name() == "agy2")
            .unwrap();
        assert_eq!(agy2.name, "gentle-orchestrator-agy2");
        assert_eq!(agy2.prefix.as_deref(), Some("agy2"));
    }

    #[test]
    fn test_configured_sdd_orchestrators_are_discovered_from_opencode() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{AccountQuota, AgentSession};
        use hudr2::orchestrators::discover_orchestrators;
        use hudr2::state::AppState;

        let tmp = tempfile::tempdir().unwrap();

        // Configurar opencode.json con SDD orchestrator y subagentes en "agents" (plural)
        let opencode_json = serde_json::json!({
            "agents": {
                "sdd-orchestrator-agy3": {
                    "mode": "primary",
                    "model": "cliproxy/agy3/gemini-3.8-flash-thinking",
                    "thinking": "high"
                },
                "sdd-explore-agy3": {
                    "mode": "subagent",
                    "model": "cliproxy/agy3/gemini-3.8-flash"
                },
                "sdd-apply-agy3": {
                    "mode": "subagent",
                    "model": "cliproxy/agy3/gemini-3.8-flash"
                },
                "sdd-verify-agy3": {
                    "mode": "subagent",
                    "model": "cliproxy/agy3/gemini-3.8-flash"
                }
            }
        });
        let opencode_file = tmp.path().join("opencode.json");
        std::fs::write(
            &opencode_file,
            serde_json::to_string_pretty(&opencode_json).unwrap(),
        )
        .unwrap();

        let empty_profiles = tmp.path().join("empty_profiles.json");
        std::fs::write(&empty_profiles, "{}").unwrap();

        unsafe {
            std::env::set_var("OPENCODE_CONFIG_PATH", opencode_file.to_str().unwrap());
            std::env::set_var("GENTLE_AI_PROFILES_PATH", empty_profiles.to_str().unwrap());
        }

        let agy3_acc = AccountQuota {
            prefix: "agy3".to_string(),
            auth_file: "agy3.json".to_string(),
            rem_5h: 92,
            reset_5h: "4h 10m".to_string(),
            rem_wk: 88,
            reset_wk: "3d 05h".to_string(),
            ..Default::default()
        };
        let accounts = vec![agy3_acc];

        // Una sesión SDD activa debe enlazar con la configuración real de OpenCode.
        let session = AgentSession {
            agent: "Sdd-Orchestrator-Agy3".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("agy3".to_string()),
            model_short: "gemini-3.8-flash".to_string(),
            model: "cliproxy/agy3/gemini-3.8-flash".to_string(),
            ..Default::default()
        };

        let panes = vec![];
        let discovered =
            discover_orchestrators(tmp.path().to_str().unwrap(), &accounts, &session, &panes);

        assert_eq!(
            discovered.len(),
            1,
            "solo el orquestador SDD primario debe entrar al inventario"
        );
        assert_eq!(discovered[0].name, "sdd-orchestrator-agy3");
        assert_eq!(
            discovered[0].status,
            hudr2::models::OrchestratorStatus::Working
        );
        assert_eq!(discovered[0].subagents.len(), 3);

        let mut state = AppState::new();
        state.collapsed_cards[4] = false; // Orquestadores
        state.collapsed_cards[5] = false; // Cuota de Modelos
        state.snapshot.orchestrators = discovered;
        state.snapshot.accounts = accounts;
        state.snapshot.agent_session = session;

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));

        assert!(screen.contains("sdd-agy3"));

        unsafe {
            std::env::remove_var("OPENCODE_CONFIG_PATH");
            std::env::remove_var("GENTLE_AI_PROFILES_PATH");
        }
    }

    #[test]
    fn test_cuota_de_modelos_multiple_simultaneous_active_subagents() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{
            AccountQuota, AgentSession, HerdrPane, OrchestratorProfile, OrchestratorStatus,
            SubAgentProfile,
        };
        use hudr2::state::AppState;

        let mut state = AppState::new();
        state.collapsed_cards[5] = false;

        let orch = OrchestratorProfile {
            name: "fleet-codex".to_string(),
            display_name: "tavocodex".to_string(),
            model: "tavocodex/gpt-5.6-sol".to_string(),
            model_short: "5.6-sol".to_string(),
            prefix: Some("tavocodex".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![
                SubAgentProfile {
                    role: "gentle-ai-worker".to_string(),
                    model: "tavocodex/gpt-5.6-terra".to_string(),
                    model_short: "5.6-terra".to_string(),
                    prefix: Some("tavocodex".to_string()),
                    thinking: Some("high".to_string()),
                },
                SubAgentProfile {
                    role: "gentle-ai-explore".to_string(),
                    model: "tavocodex/gpt-5.6-luna".to_string(),
                    model_short: "5.6-luna".to_string(),
                    prefix: Some("tavocodex".to_string()),
                    thinking: Some("medium".to_string()),
                },
                SubAgentProfile {
                    role: "review-risk".to_string(),
                    model: "gianniclaude/claude-sonnet-5-5".to_string(),
                    model_short: "claude-sonnet-5-5".to_string(),
                    prefix: Some("gianniclaude".to_string()),
                    thinking: Some("high".to_string()),
                },
            ],
            ..Default::default()
        };

        state.snapshot.orchestrators = vec![orch];
        let acc = AccountQuota {
            prefix: "tavocodex".to_string(),
            auth_file: "codex.json".to_string(),
            rem_5h: 100,
            reset_5h: "plus".to_string(),
            rem_wk: 100,
            reset_wk: "plus".to_string(),
            ..Default::default()
        };
        state.snapshot.accounts = vec![acc];

        // Sesión activa ejecutando worker en working
        state.snapshot.agent_session = AgentSession {
            agent: "gentle-ai-worker".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("tavocodex".to_string()),
            model_short: "5.6-terra".to_string(),
            model: "tavocodex/gpt-5.6-terra".to_string(),
            ..Default::default()
        };

        // Y simultáneamente un pane subordinado en Herdr ejecutando explore en working
        let mut pane_tokens = std::collections::HashMap::new();
        pane_tokens.insert("agent".to_string(), "gentle-ai-explore".to_string());
        pane_tokens.insert("agent_status".to_string(), "working".to_string());
        pane_tokens.insert("model".to_string(), "5.6-luna".to_string());

        let explore_pane = HerdrPane {
            pane_id: "pane_explore_1".to_string(),
            agent: Some("gentle-ai-explore".to_string()),
            agent_status: Some("working".to_string()),
            tokens: pane_tokens,
            ..Default::default()
        };
        state.snapshot.panes = vec![explore_pane];

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));

        // AMBOS subagentes activos deben mostrar '>' simultáneamente
        assert!(
            screen.contains("> worker"),
            "Worker debe estar activo con '>'"
        );
        assert!(
            screen.contains("> explore"),
            "Explore debe estar activo simultáneamente con '>'"
        );
        // El subagente inactivo debe permanecer en '○'
        assert!(
            screen.contains("○ rev-4r"),
            "rev-4r debe permanecer inactivo en '○'"
        );
    }

    #[test]
    fn test_cuota_de_modelos_selects_orchestrator_matching_active_session_prefix() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{AccountQuota, AgentSession, OrchestratorProfile, OrchestratorStatus};
        use hudr2::state::AppState;

        let mut state = AppState::new();
        state.collapsed_cards[5] = false; // Expandir Cuota de Modelos

        // Dos orquestadores SDD en estado Idle: sdd-agy (primero) y sdd-agy2 (segundo)
        let orch1 = OrchestratorProfile {
            name: "sdd-orchestrator-agy".to_string(),
            display_name: "sdd-agy".to_string(),
            model: "cliproxy/agy/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            prefix: Some("agy".to_string()),
            status: OrchestratorStatus::Idle,
            ..Default::default()
        };
        let orch2 = OrchestratorProfile {
            name: "sdd-orchestrator-agy2".to_string(),
            display_name: "sdd-agy2".to_string(),
            model: "cliproxy/agy2/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            prefix: Some("agy2".to_string()),
            status: OrchestratorStatus::Idle,
            ..Default::default()
        };

        state.snapshot.orchestrators = vec![orch1, orch2];
        state.snapshot.accounts = vec![
            AccountQuota {
                prefix: "agy".to_string(),
                auth_file: "agy.json".to_string(),
                rem_5h: 90,
                rem_wk: 80,
                ..Default::default()
            },
            AccountQuota {
                prefix: "agy2".to_string(),
                auth_file: "agy2.json".to_string(),
                rem_5h: 95,
                rem_wk: 85,
                ..Default::default()
            },
        ];

        // Sesión activa del espacio actual configurada con agy2 (ej. espacio UNED)
        state.snapshot.agent_session = AgentSession {
            agent: "sdd-orchestrator-agy2".to_string(),
            agent_status: "idle".to_string(),
            local_prefix: Some("agy2".to_string()),
            model_short: "gemini-3.8-flash".to_string(),
            model: "cliproxy/agy2/gemini-3.8-flash".to_string(),
            ..Default::default()
        };

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 50);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));

        // Card Cuota de Modelos DEBE titularse sdd-agy2 por afinidad de sesión, NO sdd-agy
        assert!(
            screen.contains("Cuota de Modelos · sdd-agy2 *"),
            "Debe seleccionar sdd-agy2 para Cuota de Modelos según el prefijo agy2 de la sesión activa"
        );
        assert!(
            !screen.contains("Cuota de Modelos · sdd-agy *"),
            "No debe seleccionar erróneamente sdd-agy"
        );
    }

    #[test]
    fn test_saldos_api_card_and_dynamic_quota_projection_with_tasks() {
        use hudr2::models::{
            AccountQuota, AgentSession, OrchestratorProfile, OrchestratorStatus, QuotaPool,
        };

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");

        unsafe {
            std::env::set_var("HUDR2_CONFIG_PATH", &cfg_path);
        }

        // 1. Guardar saldo prepago de $20.00 para tavoclaude
        let _ = hudr2::state::save_account_budget(
            &cfg_path,
            "tavoclaude",
            Some(20.0),
            0.0,
            Some("sess-01".to_string()),
        );

        let mut state = AppState::with_config(Some(cfg_path), None);
        state.collapsed_cards[4] = false; // Orquestadores
        state.collapsed_cards[5] = false; // Cuota de Modelos
        state.collapsed_cards[6] = false; // Saldos API

        let acc_tavo = AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            rem_5h: 100,
            rem_wk: 100,
            pools: vec![
                QuotaPool {
                    label: "Claude API".to_string(),
                    percent: 100,
                    reset: "api-key".to_string(),
                    pace: "$0.000".to_string(),
                },
                QuotaPool {
                    label: "Claude Saldo".to_string(),
                    percent: 100,
                    reset: "api-key".to_string(),
                    pace: "$20.00".to_string(),
                },
            ],
            ..Default::default()
        };

        let acc_codex = AccountQuota {
            prefix: "tavocodex".to_string(),
            auth_file: "tavocodex.json".to_string(),
            reset_5h: "plus".to_string(),
            reset_wk: "plus".to_string(),
            rem_5h: 100,
            rem_wk: 100,
            pools: vec![QuotaPool {
                label: "Codex Plus".to_string(),
                percent: 100,
                reset: "plus".to_string(),
                pace: "Suscripción".to_string(),
            }],
            ..Default::default()
        };

        state.snapshot.accounts = vec![acc_tavo, acc_codex];
        state.snapshot.balances.insert(
            "tavoclaude".into(),
            hudr2::quotas::balances::Balance::Estimate {
                reference: 20.,
                spent: 2.5,
                turns: 10,
            },
        );

        let orch_tavo = OrchestratorProfile {
            name: "fleet-tavo".to_string(),
            display_name: "tavoclaude".to_string(),
            model: "tavoclaude/claude-opus-5-5".to_string(),
            model_short: "claude-opus-5-5".to_string(),
            prefix: Some("tavoclaude".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![hudr2::models::SubAgentProfile {
                role: "worker".to_string(),
                model: "claude-opus-5-5".to_string(),
                model_short: "claude-opus-5-5".to_string(),
                prefix: Some("tavoclaude".to_string()),
                thinking: None,
            }],
            ..Default::default()
        };
        state.snapshot.orchestrators = vec![orch_tavo];

        // Sesión activa con 10 tareas completadas y $2.50 acumulados (promedio $0.25/req)
        state.snapshot.agent_session = AgentSession {
            session_id: Some("sess-01".to_string()),
            agent: "fleet-tavo".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("tavoclaude".to_string()),
            model: "tavoclaude/claude-opus-5-5".to_string(),
            model_short: "claude-opus-5-5".to_string(),
            cost: 2.50,
            last_turn_cost: 0.25,
            turn_count: 10,
            ..Default::default()
        };

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 54);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));
        // Verificar Card Saldos API
        assert!(screen.contains("Saldos API · 1 perfil"));
        assert!(screen.contains("tavoclaude"));
        assert!(screen.contains("87%")); // (17.50 / 20.0) * 100 = 87.5% -> 87%
        assert!(screen.contains("$17.50 disp"));
        assert!(screen.contains("[editar]"));

        // Proyección dinámica de tareas restantes: $17.50 / $0.25 = ~70 reqs
        assert!(screen.contains("cuenta: $2.500"));
        assert!(screen.contains("$0.250/req"));
        assert!(screen.contains("70 reqs disp"));

        // Consola oficial de facturación con link
        assert!(screen.contains("Anthropic Console"));
        assert!(screen.contains("[visitar ->]"));

        // Bounds interactivos registrados
        assert!(
            render_out
                .bounds
                .iter()
                .any(|b| b.action_type == Some("edit_balance")
                    && b.action_path.as_deref() == Some("tavoclaude"))
        );
        assert!(
            render_out
                .bounds
                .iter()
                .any(|b| b.action_type == Some("open_billing_url")
                    && b.action_path.as_deref() == Some("https://platform.claude.com/spending"))
        );

        // Verificar sincronización en Cuota de Modelos
        assert!(screen.contains("Cuota de Modelos · tavoclaude"));
        assert!(screen.contains("$17.50 disp"));

        // Ahora simular agotamiento de saldo ($21.00 de gasto superando los $20.00 de presupuesto)
        state.snapshot.agent_session.cost = 21.00;
        state.snapshot.agent_session.turn_count = 84;
        state.snapshot.balances.insert(
            "tavoclaude".into(),
            hudr2::quotas::balances::Balance::Estimate {
                reference: 20.,
                spent: 21.,
                turns: 84,
            },
        );
        let render_exhausted = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 54);
        let screen_exhausted = ui::strip_ansi(&render_exhausted.lines.join("\n"));

        assert!(screen_exhausted.contains("[SALDO AGOTADO]"));

        unsafe {
            std::env::remove_var("HUDR2_CONFIG_PATH");
        }
    }

    #[test]
    fn test_saldos_api_does_not_project_gemini_cost_onto_unused_api_account() {
        use hudr2::models::{AccountQuota, AgentSession, OrchestratorProfile, OrchestratorStatus};

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");
        unsafe {
            std::env::set_var("HUDR2_CONFIG_PATH", &cfg_path);
        }
        let _ = hudr2::state::save_account_budget(
            &cfg_path,
            "tavoclaude",
            Some(35.55),
            0.0,
            Some("gemini-session".to_string()),
        );

        let mut state = AppState::with_config(Some(cfg_path), None);
        state.collapsed_cards[5] = false;
        state.collapsed_cards[6] = false;
        state.snapshot.accounts = vec![AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            rem_5h: 100,
            rem_wk: 100,
            ..Default::default()
        }];
        state.snapshot.orchestrators = vec![OrchestratorProfile {
            name: "sdd-orchestrator-agy2".to_string(),
            display_name: "sdd-agy2".to_string(),
            model: "cliproxy/agy2/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            prefix: Some("agy2".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![hudr2::models::SubAgentProfile {
                role: "explore".to_string(),
                model: "tavoclaude/claude-opus-5-5".to_string(),
                model_short: "claude-opus-5-5".to_string(),
                prefix: Some("tavoclaude".to_string()),
                thinking: None,
            }],
            ..Default::default()
        }];
        state.snapshot.agent_session = AgentSession {
            session_id: Some("gemini-session".to_string()),
            agent: "sdd-orchestrator-agy2".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("agy2".to_string()),
            model: "cliproxy/agy2/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            cost: 0.068,
            turn_count: 34,
            ..Default::default()
        };

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 54);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));
        assert!(screen.contains("tavoclaude"));
        assert!(screen.contains("saldo por confirmar"));
        assert!(!screen.contains("$35.55 disp"));
        assert!(!screen.contains("sesión: $0.068"));

        unsafe {
            std::env::remove_var("HUDR2_CONFIG_PATH");
        }
    }

    #[test]
    fn legacy_balance_requests_confirmation_without_publishing_old_balance() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("hud.json");
        let legacy = r#"{"account_budgets":{"sample":{"budget":1.43,"session_id":"A","baseline_cost":0.42}}}"#;
        std::fs::write(&cfg, legacy).unwrap();
        let mut st = AppState::with_config(Some(cfg.clone()), None);
        st.snapshot.accounts.push(hudr2::models::AccountQuota {
            prefix: "sample".into(),
            reset_5h: "api-key".into(),
            auth_file: "config.yaml#sample".into(),
            ..Default::default()
        });
        let screen = ui::strip_ansi(
            &ui::render_screen(&st.snapshot, &[false; 13], None, 64)
                .lines
                .join("\n"),
        );
        assert!(screen.contains("por confirmar"), "{screen}");
        assert!(!screen.contains("$1.43"));
        st.start_edit_balance("sample");
        assert_eq!(st.balance_input_buffer, "1.43");
        assert_eq!(std::fs::read_to_string(cfg).unwrap(), legacy);
    }

    #[test]
    fn account_balance_follows_qualified_records_across_sessions_once() {
        use hudr2::quotas::balances::read_balances;
        use rusqlite::{Connection, params};
        use serde_json::json;
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("usage.db");
        let cfg = tmp.path().join("config.json");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE session_v2(id TEXT PRIMARY KEY); CREATE TABLE session_message(id INTEGER PRIMARY KEY, session_id TEXT,type TEXT,time_updated INTEGER,data TEXT)").unwrap();
        let insert = |sid, model: &str, cost, completed, tokens: serde_json::Value| {
            conn.execute("INSERT INTO session_message(session_id,type,time_updated,data) VALUES(?,'assistant',?,?)",params![sid,completed,json!({"time":{"completed":completed},"model":{"id":model,"providerID":"cliproxy"},"cost":cost,"tokens":tokens}).to_string()]).unwrap();
        };
        let save = |budget, at| {
            std::fs::write(&cfg,json!({"account_budgets":{"tavoclaude":{"budget":budget,"usage_db":db,"confirmed_at_ms":at}}}).to_string()).unwrap()
        };
        let check = |expected: f64| {
            let value = read_balances(&cfg, &db)["tavoclaude"].values().1.unwrap();
            assert!(
                (value - expected).abs() < 1e-9,
                "expected {expected}, got {value}"
            );
        };
        save(1.43, 100);
        for _ in 0..6 {
            insert("A", "foreign/claude", 0.1, 101, json!(null));
        }
        insert(
            "A",
            "tavoclaude/claude-opus-5-5",
            0.0,
            102,
            json!({"input":4,"output":103,"reasoning":65,"cache":{"write":54997}}),
        );
        check(1.151639);
        // A child may declare its proxy in providerID or in the qualified model route.
        for (provider, model, cost, expected) in [
            (Some("cpamc"), "tavoclaude/claude", 0.10, 1.051639),
            (None, "cpamc/tavoclaude/claude", 0.01, 1.041639),
            (Some("CpAmC"), "CPaMc/tavoclaude/claude", 0.02, 1.021639),
            (None, "CLIPROXY/tavoclaude/claude", 0.03, 0.991639),
            (Some("other"), "cpamc/tavoclaude/claude", 8.0, 0.991639),
            (None, "tavoclaude/claude", 8.0, 0.991639),
        ] {
            let data = json!({"providerID":provider,"modelID":model,"cost":cost,"time":{"completed":102}});
            conn.execute("INSERT INTO session_message(session_id,type,time_updated,data) VALUES('A-child','assistant',102,?)", [data.to_string()]).unwrap();
            check(expected);
        }
        save(1.15, 102);
        insert(
            "A",
            "tavoclaude/claude-opus-5-5",
            0.0,
            103,
            json!({"input":4,"output":82,"reasoning":26,"cache":{"write":55116}}),
        );
        check(0.872244);
        insert("B", "claude-opus-5-5", 8.0, 104, json!(null));
        check(0.872244);
        insert("B-child", "tavoclaude/claude", 0.05, 105, json!(null));
        insert("B-child-other", "foreign/claude", 1.0, 106, json!(null));
        check(0.822244);
        check(0.822244);
    }

    #[test]
    fn test_cuota_de_modelos_rejects_same_role_with_wrong_account() {
        use hudr2::models::{AccountQuota, AgentSession, OrchestratorProfile, OrchestratorStatus};

        let mut state = AppState::new();
        state.collapsed_cards[5] = false;
        state.snapshot.accounts = vec![
            AccountQuota {
                prefix: "agy2".to_string(),
                rem_5h: 99,
                rem_wk: 91,
                ..Default::default()
            },
            AccountQuota {
                prefix: "tavoclaude".to_string(),
                auth_file: "config.yaml#tavoclaude".to_string(),
                reset_5h: "api-key".to_string(),
                reset_wk: "api-key".to_string(),
                ..Default::default()
            },
        ];
        state.snapshot.orchestrators = vec![OrchestratorProfile {
            name: "sdd-orchestrator-agy2".to_string(),
            display_name: "sdd-agy2".to_string(),
            model: "cliproxy/agy2/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            prefix: Some("agy2".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![hudr2::models::SubAgentProfile {
                role: "worker".to_string(),
                model: "tavoclaude/claude-opus-5-5".to_string(),
                model_short: "claude-opus-5-5".to_string(),
                prefix: Some("tavoclaude".to_string()),
                thinking: None,
            }],
            ..Default::default()
        }];
        state.snapshot.agent_session = AgentSession {
            agent: "worker".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("agy2".to_string()),
            model: "cliproxy/agy2/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            ..Default::default()
        };

        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 54);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));
        assert!(
            screen.contains("○ worker"),
            "wrong-account worker must stay inactive"
        );
        assert!(
            !screen.contains("> worker"),
            "role alone must not mark a subagent active"
        );
    }

    #[test]
    fn test_opencode_api_child_sessions_drive_subagent_activity_and_api_cost() {
        use hudr2::models::{AccountQuota, AgentSession};

        let accounts = vec![
            AccountQuota {
                prefix: "agy2".to_string(),
                ..Default::default()
            },
            AccountQuota {
                prefix: "tavoclaude".to_string(),
                auth_file: "config.yaml#tavoclaude".to_string(),
                reset_5h: "api-key".to_string(),
                reset_wk: "api-key".to_string(),
                ..Default::default()
            },
        ];
        let payload = serde_json::json!({
            "data": [
                {
                    "id": "ses_root",
                    "agent": "sdd-orchestrator-agy2",
                    "model": {"providerID": "cliproxy", "id": "agy2/gemini-3.8-flash-high"},
                    "cost": 0.0,
                    "tokens": {"input": 1000, "output": 100, "cache": {"read": 0, "write": 0}},
                    "time": {"created": 10, "updated": 50, "busy": 11},
                    "location": {"directory": "D:/workspace"}
                },
                {
                    "id": "ses_worker",
                    "parentID": "ses_root",
                    "agent": "worker",
                    "model": {"providerID": "cliproxy", "id": "tavoclaude/claude-opus-5-5"},
                    "cost": 0.42,
                    "tokens": {"input": 500, "output": 50, "cache": {"read": 25, "write": 0}},
                    "time": {"created": 20, "updated": 40, "busy": 21},
                    "location": {"directory": "D:/workspace"}
                },
                {
                    "id": "ses_explore",
                    "parentID": "ses_root",
                    "agent": "explore",
                    "model": {"providerID": "cliproxy", "id": "agy2/gemini-3.8-flash-high"},
                    "cost": 0.0,
                    "tokens": {"input": 200, "output": 20, "cache": {"read": 0, "write": 0}},
                    "time": {"created": 25, "updated": 35, "busy": 26, "idle": 36},
                    "location": {"directory": "D:/workspace"}
                }
            ]
        });
        let mut session = AgentSession::default();

        hudr2::opencode::apply_api_session_telemetry(
            &mut session,
            "D:/workspace",
            &accounts,
            &payload,
        );

        assert_eq!(session.subagent_invocations.len(), 2);
        let worker = session
            .subagent_invocations
            .iter()
            .find(|item| item.role == "worker")
            .unwrap();
        assert_eq!(worker.status, "working");
        assert_eq!(worker.local_prefix.as_deref(), Some("tavoclaude"));
        assert!((worker.cost - 0.42).abs() < f64::EPSILON);
        assert_eq!(worker.started_at, Some(20));
        assert_eq!(worker.finished_at, None);

        let explore = session
            .subagent_invocations
            .iter()
            .find(|item| item.role == "explore")
            .unwrap();
        assert_eq!(explore.status, "idle");
        assert_eq!(explore.finished_at, Some(36));

        let (cost, tasks) =
            hudr2::quotas::cliproxy::api_account_attributed_usage(&accounts[1], &session, &[]);
        assert!((cost - 0.42).abs() < f64::EPSILON);
        assert_eq!(tasks, 1);

        let orch = hudr2::models::OrchestratorProfile {
            name: "sdd-orchestrator-agy2".to_string(),
            display_name: "sdd-agy2".to_string(),
            model: "cliproxy/agy2/gemini-3.8-flash-high".to_string(),
            model_short: "gemini-3.8-flash".to_string(),
            prefix: Some("agy2".to_string()),
            status: hudr2::models::OrchestratorStatus::Working,
            subagents: vec![
                hudr2::models::SubAgentProfile {
                    role: "worker".to_string(),
                    model: "tavoclaude/claude-opus-5-5".to_string(),
                    model_short: "claude-opus-5-5".to_string(),
                    prefix: Some("tavoclaude".to_string()),
                    thinking: None,
                },
                hudr2::models::SubAgentProfile {
                    role: "explore".to_string(),
                    model: "agy2/gemini-3.8-flash-high".to_string(),
                    model_short: "gemini-3.8-flash".to_string(),
                    prefix: Some("agy2".to_string()),
                    thinking: None,
                },
            ],
            ..Default::default()
        };
        let mut state = AppState::new();
        state.collapsed_cards[5] = false;
        state.snapshot.accounts = accounts;
        state.snapshot.orchestrators = vec![orch];
        state.snapshot.agent_session = session;
        let render_out = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 80);
        let screen = ui::strip_ansi(&render_out.lines.join("\n"));
        assert!(screen.contains("> worker"));
        assert!(screen.contains("● explore"));
        assert!(screen.contains("ini 00:00:20 · fin activo"));
        assert!(screen.contains("$0.420 · 550 tok"));
        assert!(screen.contains("ini 00:00:25 · fin 00:00:36"));
        assert!(screen.contains("220 tok"));
    }

    #[test]
    fn test_orquestadores_friendly_keyed_profiles_match_complete_aliases() {
        use hudr2::models::{AgentSession, OrchestratorStatus};
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".gentle-ai");
        std::fs::create_dir(&dir).unwrap();
        let aliases = [
            ("gentle-orchestrator-gianni", "gianniclaude"),
            ("gentle-orchestrator-clas", "clasclaude"),
            ("gentle-orchestrator-codex", "tavocodex"),
            ("fleet-tavo", "tavoclaude"),
        ];
        let mut config = serde_json::json!({"profiles":{}});
        for (_, key) in aliases {
            config["profiles"][key] = serde_json::json!({"orchestrator":{"model":format!("{key}/model")}});
        }
        std::fs::write(dir.join("profiles.json"), config.to_string()).unwrap();
        for (agent, key) in aliases {
            let session = AgentSession { session_id: Some("root".into()), agent: agent.into(), agent_status: "working".into(), ..Default::default() };
            let profiles = hudr2::orchestrators::discover_orchestrators(tmp.path().to_str().unwrap(), &[], &session, &[]);
            let working: Vec<_> = profiles.iter().filter(|p| p.status == OrchestratorStatus::Working).map(|p| p.display_name()).collect();
            assert_eq!(working, [key], "{agent}");
        }
    }

    #[test]
    fn test_orquestadores_compound_identity_does_not_activate_aliases() {
        use hudr2::models::{AgentSession, HerdrPane, OrchestratorStatus, SubagentInvocation};
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let cwd = tmp.path().to_str().unwrap();
        std::fs::create_dir(tmp.path().join(".gentle-ai")).unwrap();
        let config = serde_json::json!({"profiles":{
            "fleet-codex":{"orchestrator":{"model":"tavocodex/gpt"}},
            "fleet-giandex":{"orchestrator":{"model":"giannicodex/gpt"}},
            "fleet-codex-giandex":{"orchestrator":{"model":"giannicodex/gpt"}}
        }});
        std::fs::write(tmp.path().join(".gentle-ai/profiles.json"), config.to_string()).unwrap();
        let session = AgentSession { session_id: Some("root".into()), agent: "Gentle-Orchestrator-Codex-Giandex".into(), agent_status: "idle".into(), subagent_invocations: vec![SubagentInvocation { status: "working".into(), ..Default::default() }], ..Default::default() };
        let pane = HerdrPane { cwd: Some(cwd.into()), agent_status: Some("working".into()), terminal_title: Some(format!("OpenCode | {}", session.agent)), ..Default::default() };
        for panes in [vec![], vec![pane.clone()], vec![pane, HerdrPane { cwd: Some(cwd.into()), agent_status: Some("working".into()), tokens: [("profile".into(), "fleet-giandex".into())].into(), ..Default::default() }]] {
            let profiles = hudr2::orchestrators::discover_orchestrators(cwd, &[], &session, &panes);
            let mut active: Vec<_> = profiles.iter().filter(|p| p.status == OrchestratorStatus::Working).map(|p| p.display_name()).collect();
            active.sort_unstable();
            assert_eq!(active, if panes.len() == 2 { vec!["codex-giandex", "giandex"] } else { vec!["codex-giandex"] });
        }
    }

    #[test]
    fn test_model_quota_session_child_identity_and_resumed_work() {
        use hudr2::models::AgentSession;
        let mut payload = serde_json::json!({"data": [
            {"id":"root", "agent":"Gentle-Orchestrator-Openai",
             "model":{"providerID":"openai","id":"gpt-6.1-sol"},
             "location":{"directory":"D:/quota-fixture"}, "time":{"created":10,"updated":30,"idle":30}},
            {"id":"child", "parentID":"root", "agent":"gentle-ai-explore",
             "model":{"providerID":"openai","id":"gpt-5.6-sol"},
             "location":{"directory":"D:/quota-fixture"}, "time":{"created":20,"busy":40,"idle":25}},
            {"id":"foreign", "agent":"gentle-orchestrator-codex",
             "location":{"directory":"D:/quota-fixture"}, "time":{"created":50,"updated":99,"busy":99}}
        ]});
        let mut session = AgentSession {
            session_id: Some("child".into()),
            ..Default::default()
        };
        hudr2::opencode::apply_api_session_telemetry(
            &mut session,
            "D:/quota-fixture",
            &[],
            &payload,
        );
        assert_eq!(session.session_id.as_deref(), Some("root"));
        assert_eq!(session.agent, "Gentle-Orchestrator-Openai");
        assert_eq!(session.subagent_invocations.len(), 1);
        assert_eq!(session.subagent_invocations[0].status, "working");
        assert_eq!(session.subagent_invocations[0].finished_at, None);
        payload["data"][1]["time"]["idle"] = serde_json::json!(45);
        hudr2::opencode::apply_api_session_telemetry(
            &mut session,
            "D:/quota-fixture",
            &[],
            &payload,
        );
        assert_eq!(session.subagent_invocations[0].status, "idle");
        assert_eq!(session.subagent_invocations[0].finished_at, Some(45));
    }

    #[test]
    fn test_model_quota_session_runtime_override_transitions() {
        use hudr2::models::{AgentSession, OrchestratorStatus};
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (name, provider, root_model, child_model, child_label, agent) in [
            ("openai", "openai", "gpt-6.1-sol", "gpt-5.6-sol", "5.6-sol", "gentle-orchestrator-openai"),
            ("openai", "openai", "gpt-6.1-sol", "gpt-5.6-sol", "5.6-sol", "Gentle-Orchestrator"),
            (
                "custom",
                "custom-provider",
                "custom-root-v2",
                "custom-child-v3",
                "custom-child-v3",
                "gentle-orchestrator-custom",
            ),
        ] {
            let profile_name = format!("fleet-{name}");
            let tmp = tempfile::tempdir().unwrap();
            let cwd = tmp.path().to_str().unwrap();
            std::fs::create_dir(tmp.path().join(".gentle-ai")).unwrap();
            std::fs::write(
                tmp.path().join(".gentle-ai/profiles.json"),
                serde_json::json!({
                    "default":"fleet-codex", "profiles":{
                        (profile_name.clone()):{
                            "orchestrator":{"model":format!("{provider}/{root_model}")},
                            "agents":{
                                "gentle-ai-explore":{"model":"zenwarp/deepseek-v4.1-flash-free"},
                                "gentle-ai-worker":{"model":"zenwarp/deepseek-v4.1-flash-free"}
                            }
                        },
                        "fleet-codex":{"orchestrator":{"model":"tavocodex/gpt-6.2-astra"},
                            "agents":{"gentle-ai-explore":{"model":"openai/gpt-5.6-sol"}}}
                    }
                })
                .to_string(),
            )
            .unwrap();
            let payload = serde_json::json!({"data":[
                {"id":"root","agent":agent,
                 "model":{"providerID":provider,"id":root_model},
                 "location":{"directory":cwd},"time":{"created":10,"idle":30}},
                {"id":"child","parentID":"root","agent":"gentle-ai-explore",
                 "model":{"providerID":provider,"id":child_model},
                 "location":{"directory":cwd},"time":{"created":20,"busy":40},
                 "tokens":{"input":500,"output":50},"cost":0.42}
            ]});
            let config_before = std::fs::read(tmp.path().join(".gentle-ai/profiles.json")).unwrap();
            let mut state = AppState::new();
            state.collapsed_cards[5] = false;
            state.snapshot.project_dir = cwd.into();
            state.snapshot.agent_session = AgentSession {
                session_id: Some("root".into()),
                ..Default::default()
            };
            hudr2::opencode::apply_api_session_telemetry(
                &mut state.snapshot.agent_session,
                cwd,
                &[],
                &payload,
            );
            for phase in ["working", "finished", "absent"] {
                if phase == "finished" {
                    let child = &mut state.snapshot.agent_session.subagent_invocations[0];
                    child.status = "idle".into();
                    child.finished_at = Some(45);
                } else if phase == "absent" {
                    state.snapshot.agent_session.subagent_invocations.clear();
                }
                state.snapshot.orchestrators = hudr2::orchestrators::discover_orchestrators(
                    cwd,
                    &[],
                    &state.snapshot.agent_session,
                    &[],
                );
                let selected = state
                    .snapshot
                    .orchestrators
                    .iter()
                    .find(|p| p.name == profile_name)
                    .unwrap();
                assert_eq!(
                    selected.status,
                    if phase == "working" {
                        OrchestratorStatus::Working
                    } else {
                        OrchestratorStatus::Idle
                    }
                );
                let foreign = state
                    .snapshot
                    .orchestrators
                    .iter_mut()
                    .find(|p| p.name == "fleet-codex")
                    .unwrap();
                assert_eq!(
                    foreign.status,
                    OrchestratorStatus::Offline,
                    "direct child must not activate a different fleet"
                );
                foreign.status = OrchestratorStatus::Working;
                for width in [40, 54, 100] {
                    let rendered =
                        ui::render_screen(&state.snapshot, &state.collapsed_cards, None, width);
                    let bounds = rendered.bounds.iter().find(|b| b.id == "pools").unwrap();
                    let card = ui::strip_ansi(
                        &rendered.lines[bounds.start_line..=bounds.end_line].join("\n"),
                    );
                    assert!(
                        card.contains(&format!("Cuota de Modelos · {name}")),
                        "{phase}: {card}"
                    );
                    assert!(
                        card.contains("○ worker"),
                        "unused sibling must stay inactive"
                    );
                    match phase {
                        "working" => {
                            assert!(card.contains("> orch"), "{card}");
                            assert!(card.contains("> explore"), "{card}");
                            assert!(card.contains(&format!("({child_label})")), "{card}");
                            assert!(card.contains("fin activo"), "{card}");
                        }
                        "finished" => {
                            assert!(card.contains("● explore"), "{card}");
                            assert!(card.contains(&format!("({child_label})")), "{card}");
                            assert!(card.contains("fin 00:00:45"), "{card}");
                        }
                        _ => {
                            assert!(card.contains("○ explore"), "{card}");
                            assert!(!card.contains("fin "), "{card}");
                        }
                    }
                    assert!(
                        rendered
                            .lines
                            .iter()
                            .all(|line| ui::string_width(line) <= width)
                    );
                }
            }
            assert_eq!(
                std::fs::read(tmp.path().join(".gentle-ai/profiles.json")).unwrap(),
                config_before
            );
        }
    }

    #[test]
    fn test_zenwarp_usage_is_actor_driven_dynamic_and_route_aware() {
        use hudr2::models::AgentSession;
        let payload = serde_json::json!({ "data": [
            { "id": "ses_root", "agent": "gentle-orchestrator", "model": {"providerID": "zenwarp", "id": "new-model-free"}, "time": {"created": 10, "updated": 50, "busy": 11}, "location": {"directory": "D:/workspace"} },
            { "id": "ses_worker_a", "parentID": "ses_root", "agent": "worker-a", "model": {"providerID": "cliproxy", "id": "zen/glm-5.3-flash-free"}, "time": {"created": 20, "updated": 40, "busy": 21}, "location": {"directory": "D:/workspace"} },
            { "id": "ses_worker_b", "parentID": "ses_root", "agent": "worker-b", "model": {"providerID": "cliproxy", "id": "zen/glm-5.3-flash-free"}, "time": {"created": 25, "updated": 45, "busy": 26, "idle": 46}, "location": {"directory": "D:/workspace"} },
            { "id": "ses_unrelated", "parentID": "ses_root", "agent": "explore", "model": {"providerID": "cliproxy", "id": "zenith/not-zenwarp"}, "time": {"created": 30, "updated": 35, "busy": 31}, "location": {"directory": "D:/workspace"} },
            { "id": "ses_similar_provider", "parentID": "ses_root", "agent": "fix", "model": {"providerID": "zenwarp-proxy", "id": "almost-zen"}, "time": {"created": 31, "updated": 36, "busy": 32}, "location": {"directory": "D:/workspace"} },
            { "id": "ses_direct_qualified", "parentID": "ses_root", "agent": "verify", "model": {"id": "zenwarp/future-model-free"}, "time": {"created": 32, "updated": 34, "busy": 33}, "location": {"directory": "D:/workspace"} }
        ]});
        let mut session = AgentSession::default();
        hudr2::opencode::apply_api_session_telemetry(&mut session, "D:/workspace", &[], &payload);
        let usages = session.zenwarp_usages();
        assert_eq!(usages.len(), 4, "only observed ZenWarp actors create rows");
        assert_eq!(
            (&usages[0].actor_id, &usages[0].model_id, &usages[0].route),
            (
                &"ses_root".to_string(),
                &"new-model-free".to_string(),
                &"direct".to_string()
            )
        );
        assert_eq!(usages[1].parent_actor_id.as_deref(), Some("ses_root"));
        assert_eq!(
            (&usages[1].model_id, &usages[1].route),
            (&"glm-5.3-flash-free".to_string(), &"cliproxy".to_string())
        );
        assert_eq!(
            (
                &usages[2].actor_id,
                &usages[2].activity_state,
                usages[2].finished_at
            ),
            (&"ses_worker_b".to_string(), &"idle".to_string(), Some(46))
        );
        assert_eq!(
            (&usages[3].model_id, &usages[3].route),
            (&"future-model-free".to_string(), &"direct".to_string())
        );
    }

    #[test]
    fn test_cuota_de_modelos_ignores_runtime_only_zenwarp_rows() {
        use hudr2::models::AgentSession;
        let mut state = AppState::new();
        state.collapsed_cards[5] = false;
        state.snapshot.agent_session = AgentSession {
            session_id: Some("ses_root".to_string()),
            provider_name: "opencode".to_string(),
            agent: "gentle-orchestrator".to_string(),
            model: "zenwarp/new-model-free".to_string(),
            model_short: "new-model-free".to_string(),
            agent_status: "working".to_string(),
            subagent_invocations: vec![hudr2::models::SubagentInvocation {
                session_id: "ses_worker".to_string(),
                role: "worker".to_string(),
                model: "cliproxy/zen/glm-5.3-flash-free".to_string(),
                model_short: "glm-5.3-flash-free".to_string(),
                status: "idle".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let rendered = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 120);
        let pools = rendered
            .bounds
            .iter()
            .find(|bound| bound.id == "pools")
            .unwrap();
        let screen = ui::strip_ansi(&rendered.lines[pools.start_line..=pools.end_line].join("\n"));
        assert!(!screen.contains("ZenWarp usage"));
        assert!(!screen.contains("new-model-free"));
        assert!(!screen.contains("glm-5.3-flash-free"));
        state.snapshot.agent_session = AgentSession::default();
        let empty = ui::strip_ansi(
            &ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 120)
                .lines
                .join("\n"),
        );
        assert!(!empty.contains("ZenWarp usage"));
    }

    #[test]
    fn test_tabbed_sidebar_rendering_and_card_distribution() {
        use hudr2::state::ActiveTab;
        let mut state = AppState::new();
        state.collapsed_cards = [false; 13];

        // 1. Pestaña 1: Sesión -> Estado, Contexto, MCP
        let out_sesion = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(ActiveTab::Sesion),
        );
        let text_sesion = out_sesion.lines.join("\n");
        assert!(text_sesion.contains("Estado"), "Sesión debe incluir Estado");
        assert!(
            text_sesion.contains("Contexto"),
            "Sesión debe incluir Contexto"
        );
        assert!(text_sesion.contains("MCP"), "Sesión debe incluir MCP");
        assert!(
            !text_sesion.contains("Integraciones"),
            "Sesión no debe incluir Integraciones"
        );
        assert!(
            !text_sesion.contains("Orquestadores"),
            "Sesión no debe incluir Orquestadores"
        );
        assert!(
            !text_sesion.contains("Cambios"),
            "Sesión no debe incluir Cambios (Git)"
        );
        assert!(
            !text_sesion.contains("Engram"),
            "Sesión no debe incluir Engram"
        );

        // 2. Pestaña 2: Código -> Proyecto, Cambios, Herramientas en ese orden exacto
        let out_codigo = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(ActiveTab::Codigo),
        );
        let text_codigo = out_codigo.lines.join("\n");
        assert!(
            text_codigo.contains("Proyecto"),
            "Código debe incluir Proyecto"
        );
        assert!(
            text_codigo.contains("Cambios"),
            "Código debe incluir Cambios (Git)"
        );
        assert!(
            text_codigo.contains("Herramientas"),
            "Código debe incluir Herramientas"
        );
        assert!(
            !text_codigo.contains("Estado"),
            "Código no debe incluir Estado"
        );
        assert!(
            !text_codigo.contains("Integraciones"),
            "Código no debe incluir Integraciones"
        );
        assert!(
            !text_codigo.contains("Orquestadores"),
            "Código no debe incluir Orquestadores"
        );

        // Verificar orden relativo en Código: Proyecto < Cambios < Herramientas
        let pos_proj = text_codigo.find("Proyecto").unwrap();
        let pos_git = text_codigo.find("Cambios").unwrap();
        let pos_tools = text_codigo.find("Herramientas").unwrap();
        assert!(
            pos_proj < pos_git,
            "Proyecto debe aparecer antes de Cambios"
        );
        assert!(
            pos_git < pos_tools,
            "Cambios debe aparecer antes de Herramientas"
        );

        // 3. Pestaña 3: Modelos -> Integraciones, Orquestadores, Cuota de Modelos, Saldos API
        state.snapshot.accounts.push(hudr2::models::AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "tavoclaude.json".to_string(),
            rem_5h: 100,
            reset_5h: "api-key".to_string(),
            rem_wk: 100,
            reset_wk: "api-key".to_string(),
            ..Default::default()
        });
        let out_modelos = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(ActiveTab::Modelos),
        );
        let text_modelos = out_modelos.lines.join("\n");
        assert!(
            text_modelos.contains("Integraciones"),
            "Modelos debe incluir Integraciones"
        );
        assert!(
            text_modelos.contains("Orquestadores"),
            "Modelos debe incluir Orquestadores"
        );
        assert!(
            text_modelos.contains("Cuota de Modelos"),
            "Modelos debe incluir Cuota de Modelos"
        );
        assert!(
            text_modelos.contains("Saldos API"),
            "Modelos debe incluir Saldos API"
        );
        assert!(
            !text_modelos.contains("Estado"),
            "Modelos no debe incluir Estado"
        );
        assert!(
            !text_modelos.contains("Proyecto"),
            "Modelos no debe incluir Proyecto"
        );
        assert!(
            !text_modelos.contains("Cambios"),
            "Modelos no debe incluir Cambios"
        );

        let pos_int = text_modelos.find("Integraciones").unwrap();
        let pos_orch = text_modelos.find("Orquestadores").unwrap();
        let pos_pools = text_modelos.find("Cuota de Modelos").unwrap();
        let pos_saldos = text_modelos.find("Saldos API").unwrap();
        assert!(
            pos_int < pos_orch,
            "Integraciones debe aparecer antes de Orquestadores"
        );
        assert!(
            pos_orch < pos_pools,
            "Orquestadores debe aparecer antes de Cuota de Modelos"
        );
        assert!(
            pos_pools < pos_saldos,
            "Cuota de Modelos debe aparecer antes de Saldos API"
        );

        // 4. Pestaña 4: Stack -> Engram, Stack · Ecosistema
        let out_stack = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(ActiveTab::Stack),
        );
        let text_stack = out_stack.lines.join("\n");
        assert!(text_stack.contains("Engram"), "Stack debe incluir Engram");
        assert!(
            text_stack.contains("Stack"),
            "Stack debe incluir Stack · Ecosistema"
        );
        assert!(
            !text_stack.contains("Estado"),
            "Stack no debe incluir Estado"
        );
        assert!(
            !text_stack.contains("Proyecto"),
            "Stack no debe incluir Proyecto"
        );

        // 5. Pestaña 5: Ajustes -> Personalizar (siempre expandida)
        let out_ajustes = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(ActiveTab::Ajustes),
        );
        let text_ajustes = out_ajustes.lines.join("\n");
        assert!(
            text_ajustes.contains("Personalizar"),
            "Ajustes debe incluir Personalizar"
        );
        assert!(
            text_ajustes.contains("Nombre"),
            "Ajustes debe mostrar la fila Nombre"
        );
        assert!(
            text_ajustes.contains("Tema"),
            "Ajustes debe mostrar la fila Tema"
        );
        assert!(
            text_ajustes.contains("Updates"),
            "Ajustes debe mostrar la fila Updates"
        );
        assert!(
            text_ajustes.contains("Alertas sonoras"),
            "Ajustes debe mostrar la fila Alertas sonoras"
        );
    }

    #[test]
    fn test_tabbed_sidebar_mouse_click_switching() {
        use hudr2::state::ActiveTab;
        let mut state = AppState::new();
        assert_eq!(state.active_tab, ActiveTab::Sesion);

        // Renderizar pestaña Sesión en ancho 48
        let out = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(state.active_tab),
        );
        state.tab_bounds = out.tab_bounds;
        state.card_bounds = out.bounds;

        // Encontrar bound de pestaña Código
        let codigo_bound = state
            .tab_bounds
            .iter()
            .find(|b| b.tab == ActiveTab::Codigo)
            .expect("bound para Código debe existir");

        // Simular clic en la columna media de Código
        let click_col = (codigo_bound.col_start + codigo_bound.col_end) / 2;
        let switched = state.handle_tab_click(click_col, codigo_bound.line, 0);
        assert_eq!(switched, Some(ActiveTab::Codigo));
        assert_eq!(state.active_tab, ActiveTab::Codigo);
        assert!(state.needs_redraw);

        // Encontrar bound de Modelos
        let modelos_bound = state
            .tab_bounds
            .iter()
            .find(|b| b.tab == ActiveTab::Modelos)
            .expect("bound para Modelos debe existir");
        let click_modelos = (modelos_bound.col_start + modelos_bound.col_end) / 2;
        let switched_modelos = state.handle_tab_click(click_modelos, modelos_bound.line, 0);
        assert_eq!(switched_modelos, Some(ActiveTab::Modelos));
        assert_eq!(state.active_tab, ActiveTab::Modelos);

        // Encontrar bound de Ajustes
        let ajustes_bound = state
            .tab_bounds
            .iter()
            .find(|b| b.tab == ActiveTab::Ajustes)
            .expect("bound para Ajustes debe existir");
        let click_ajustes = (ajustes_bound.col_start + ajustes_bound.col_end) / 2;
        let switched_ajustes = state.handle_tab_click(click_ajustes, ajustes_bound.line, 0);
        assert_eq!(switched_ajustes, Some(ActiveTab::Ajustes));
        assert_eq!(state.active_tab, ActiveTab::Ajustes);
    }

    #[test]
    fn test_tabbed_sidebar_cycle_next_prev() {
        use hudr2::state::ActiveTab;
        let mut state = AppState::new();
        assert_eq!(state.active_tab, ActiveTab::Sesion);

        assert_eq!(state.next_tab(), ActiveTab::Codigo);
        assert_eq!(state.next_tab(), ActiveTab::Modelos);
        assert_eq!(state.next_tab(), ActiveTab::Stack);
        assert_eq!(state.next_tab(), ActiveTab::Ajustes);
        assert_eq!(state.next_tab(), ActiveTab::Sesion); // wrap around

        assert_eq!(state.prev_tab(), ActiveTab::Ajustes);
        assert_eq!(state.prev_tab(), ActiveTab::Stack);
        assert_eq!(state.prev_tab(), ActiveTab::Modelos);
        assert_eq!(state.prev_tab(), ActiveTab::Codigo);
        assert_eq!(state.prev_tab(), ActiveTab::Sesion);
    }

    #[test]
    fn test_tabbed_view_config_persistence_and_toggle() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_path = tmp.path().join("hudr2.json");

        let mut st = AppState::with_config(Some(cfg_path.clone()), None);
        assert!(st.tabbed, "Tabbed mode debe ser true por omisión");
        assert!(st.snapshot.tabbed_view);

        // Asegurar tarjeta personalizar expandida
        if st.collapsed_cards[12] {
            st.toggle_card(12);
        }
        let render_out = ui::render_screen(&st.snapshot, &st.collapsed_cards, None, 48);
        st.card_bounds = render_out.bounds;

        let toggle_line = st
            .card_bounds
            .iter()
            .find(|b| b.id == "toggle_tabbed_view")
            .map(|b| b.start_line)
            .expect("bound para toggle_tabbed_view debe existir en Personalizar");

        // Simular clic en toggle_tabbed_view: true -> false (modo vertical)
        let action = st.handle_mouse_click(toggle_line, 0);
        assert_eq!(action, Some(ClickAction::ToggleTabbedView(false)));
        assert!(!st.tabbed);
        assert!(!st.snapshot.tabbed_view);

        // Verificar persistencia en disco
        let st2 = AppState::with_config(Some(cfg_path.clone()), None);
        assert!(
            !st2.tabbed,
            "El modo vertical (tabbed: false) debe persistir en hudr2.json"
        );
        assert!(!st2.snapshot.tabbed_view);

        // Simular segundo clic: false -> true (modo pestañas)
        let action2 = st.handle_mouse_click(toggle_line, 0);
        assert_eq!(action2, Some(ClickAction::ToggleTabbedView(true)));
        assert!(st.tabbed);
        assert!(st.snapshot.tabbed_view);

        let st3 = AppState::with_config(Some(cfg_path), None);
        assert!(
            st3.tabbed,
            "El modo pestañas (tabbed: true) debe persistir en hudr2.json"
        );
        assert!(st3.snapshot.tabbed_view);
    }

    #[test]
    fn test_estado_card_renders_all_statuses_non_git_unique_dirty_and_enabled_mcps() {
        use hudr2::models::{GitFileChange, McpConfigShape, McpScope, McpServer};
        use hudr2::state::ActiveTab;

        let mut state = AppState::new();
        state.snapshot.project_dir = "D:/workspace/demo".to_string();
        state.snapshot.engram.project = "hudr2-x".to_string();
        state.snapshot.agent_session.model_short = "gemini-3.8-flash-high".to_string();
        state.snapshot.agent_session.all_active_prefixes.insert("agy2".to_string());
        state.snapshot.agent_session.all_active_prefixes.insert("agy".to_string());
        state.snapshot.mcps = vec![
            McpServer {
                name: "engram".to_string(),
                mcp_type: "local".to_string(),
                enabled: true,
                scope: McpScope::Global,
                shape: McpConfigShape::Servers,
                source: "opencode.json".to_string(),
            },
            McpServer {
                name: "context7".to_string(),
                mcp_type: "remote".to_string(),
                enabled: true,
                scope: McpScope::Global,
                shape: McpConfigShape::Servers,
                source: "opencode.json".to_string(),
            },
            McpServer {
                name: "disabled-srv".to_string(),
                mcp_type: "local".to_string(),
                enabled: false,
                scope: McpScope::Global,
                shape: McpConfigShape::Servers,
                source: "opencode.json".to_string(),
            },
        ];

        // 1. Status states + non-git ("sin git")
        let cases = [
            ("working", ">> WORKING"),
            ("blocked", "! bloqueado"),
            ("ready", "+ listo"),
            ("idle", "-- idle"),
        ];
        for (status, expected_badge) in cases {
            state.snapshot.agent_session.agent_status = status.to_string();
            state.snapshot.git.has_git = false;
            state.snapshot.git.branch = "main".to_string();

            let out = ui::render_screen_tabbed(
                &state.snapshot,
                &state.collapsed_cards,
                None,
                None,
                &[],
                &state.hidden_cards,
                48,
                hudr2::theme::active_theme(),
                Some(ActiveTab::Sesion),
            );
            let plain = ui::strip_ansi(&out.lines.join("\n"));
            assert!(
                plain.contains(expected_badge),
                "status '{status}' debe renderizar '{expected_badge}':\n{plain}"
            );
            assert!(
                plain.contains("sin git") && !plain.contains("# main"),
                "has_git=false debe renderizar 'sin git' y no '# main':\n{plain}"
            );
        }

        // 2. Untracked-only dirty count -> ±2 (not ±0)
        state.snapshot.git.has_git = true;
        state.snapshot.git.is_clean = false;
        state.snapshot.git.modified = 0;
        state.snapshot.git.staged = 0;
        state.snapshot.git.untracked = 2;
        state.snapshot.git.files = vec![
            GitFileChange {
                path: "new1.rs".to_string(),
                status_code: "?".to_string(),
                added: 0,
                deleted: 0,
            },
            GitFileChange {
                path: "new2.rs".to_string(),
                status_code: "?".to_string(),
                added: 0,
                deleted: 0,
            },
        ];
        let out_untracked = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let plain_untracked = ui::strip_ansi(&out_untracked.lines.join("\n"));
        assert!(
            plain_untracked.contains("# main ±2"),
            "2 untracked deben mostrarse como ±2:\n{plain_untracked}"
        );

        // 3. Single MM file (modified=1, staged=1, files.len()=1) -> ±1 (not ±2)
        state.snapshot.git.modified = 1;
        state.snapshot.git.staged = 1;
        state.snapshot.git.untracked = 0;
        state.snapshot.git.files = vec![GitFileChange {
            path: "src/lib.rs".to_string(),
            status_code: "M".to_string(),
            added: 1,
            deleted: 0,
        }];
        let out_mm = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let plain_mm = ui::strip_ansi(&out_mm.lines.join("\n"));
        assert!(
            plain_mm.contains("# main ±1"),
            "1 archivo MM debe mostrarse como ±1:\n{plain_mm}"
        );

        // 4. Footer counts only enabled MCPs (2, not 3), uses engram.project, and sorts prefixes deterministically
        assert!(
            plain_mm.contains("2 MCPs") && !plain_mm.contains("3 MCPs"),
            "Estado debe contar solo MCPs habilitados (2 MCPs):\n{plain_mm}"
        );
        assert!(
            plain_mm.contains("mem: hudr2-x"),
            "Estado debe mostrar engram.project en footer:\n{plain_mm}"
        );
        assert!(
            plain_mm.contains("* agy * * agy2 *"),
            "all_active_prefixes debe renderizarse en orden alfabético determinista:\n{plain_mm}"
        );
    }

    #[test]
    fn test_herdr_pi_opencode_isolation_and_estado_status_truth() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::AgentSession;
        use hudr2::opencode::{apply_api_session_telemetry, read_opencode_session};
        use hudr2::pi::{apply_pane_metadata_tokens, read_pi_session_file, try_read_pi_session};
        use rusqlite::Connection;
        use serde_json::json;
        use std::collections::HashMap;

        struct EnvGuard {
            prev_oc: Option<String>,
            prev_pi: Option<String>,
        }
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                unsafe {
                    if let Some(ref v) = self.prev_oc {
                        std::env::set_var("OPENCODE_DB_PATH", v);
                    } else {
                        std::env::remove_var("OPENCODE_DB_PATH");
                    }
                    if let Some(ref v) = self.prev_pi {
                        std::env::set_var("PI_SESSION_PATH", v);
                    } else {
                        std::env::remove_var("PI_SESSION_PATH");
                    }
                }
            }
        }
        let _env_guard = EnvGuard {
            prev_oc: std::env::var("OPENCODE_DB_PATH").ok(),
            prev_pi: std::env::var("PI_SESSION_PATH").ok(),
        };
        unsafe {
            std::env::remove_var("PI_SESSION_PATH");
        }

        // 1. OpenCode pane carrying Herdr tokens must NOT be hijacked by try_read_pi_session
        let mut oc_tokens = HashMap::new();
        oc_tokens.insert("ctx_tok".to_string(), "12000".to_string());
        let oc_pane = HerdrPane {
            pane_id: "tab_oc:p_oc".to_string(),
            tab_id: Some("tab_oc".to_string()),
            cwd: Some("D:/my-opencode-proj".to_string()),
            focused: true,
            agent_status: Some("working".to_string()),
            agent: Some("opencode".to_string()),
            agent_session_id: Some("ses_oc_1".to_string()),
            tokens: oc_tokens,
            ..Default::default()
        };
        let pi_foreign_pane = HerdrPane {
            pane_id: "tab_pi:p_pi".to_string(),
            tab_id: Some("tab_pi".to_string()),
            cwd: Some("D:/other-pi-proj".to_string()),
            focused: true,
            agent_status: Some("working".to_string()),
            agent: Some("pi".to_string()),
            agent_session_id: Some("D:/other-pi-proj/.pi/sessions/foreign.jsonl".to_string()),
            ..Default::default()
        };
        let hud_self_pane = HerdrPane {
            pane_id: "tab_oc:hud".to_string(),
            tab_id: Some("tab_oc".to_string()),
            cwd: Some("D:/my-opencode-proj".to_string()),
            focused: true,
            agent_status: None,
            ..Default::default()
        };

        // 1a. Tab with OpenCode pane + foreign Pi pane -> try_read_pi_session returns None
        assert!(
            try_read_pi_session(
                "D:/my-opencode-proj",
                &[oc_pane.clone(), pi_foreign_pane.clone(), hud_self_pane.clone()],
                &[],
                Some("tab_oc:hud"),
                Some("tab_oc"),
            )
            .is_none(),
            "OpenCode pane con tokens + pane Pi ajeno no debe secuestrarse por try_read_pi_session"
        );

        // 1b. No local Pi pane at all, only foreign Pi pane -> returns None
        assert!(
            try_read_pi_session(
                "D:/my-opencode-proj",
                &[pi_foreign_pane],
                &[],
                Some("tab_oc:hud"),
                Some("tab_oc"),
            )
            .is_none(),
            "Pane Pi en otro cwd no debe secuestrar un workspace distinto"
        );

        // 2. read_opencode_session skips HUDR2's own focused pane and picks working OpenCode pane
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY, agent TEXT, model TEXT, directory TEXT,
                title TEXT, time_updated INTEGER, time_archived INTEGER,
                tokens_input INTEGER, tokens_output INTEGER, cost REAL
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO session_v2 (id, agent, model, directory, title, time_updated, time_archived, tokens_input, tokens_output, cost)
             VALUES ('ses_oc_1', 'opencode-orch', 'cliproxy/agy/gemini-3.8-flash-high', 'D:/my-opencode-proj', 'oc', 2000, NULL, 100, 10, 0.01)",
            [],
        )
        .unwrap();
        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }
        let oc_session = read_opencode_session(
            "D:/my-opencode-proj",
            &[hud_self_pane, oc_pane],
            &[],
            Some("tab_oc:hud"),
            None,
        );
        assert_eq!(
            oc_session.agent_status, "working",
            "read_opencode_session debe ignorar el pane propio del HUD aunque tenga foco"
        );

        // 3. apply_api_session_telemetry status timestamp comparison & null handling
        let mut api_ses = AgentSession {
            session_id: Some("ses_oc_1".to_string()),
            agent_status: "blocked".to_string(),
            ..Default::default()
        };
        apply_api_session_telemetry(
            &mut api_ses,
            "D:/my-opencode-proj",
            &[],
            &json!({ "data": [{ "id": "ses_oc_1", "time": { "idle": null, "busy": 50 }, "location": { "directory": "D:/my-opencode-proj" } }] }),
        );
        assert_eq!(api_ses.agent_status, "working");

        apply_api_session_telemetry(
            &mut api_ses,
            "D:/my-opencode-proj",
            &[],
            &json!({ "data": [{ "id": "ses_oc_1", "time": { "busy": 50, "idle": 40 }, "location": { "directory": "D:/my-opencode-proj" } }] }),
        );
        assert_eq!(api_ses.agent_status, "working");

        apply_api_session_telemetry(
            &mut api_ses,
            "D:/my-opencode-proj",
            &[],
            &json!({ "data": [{ "id": "ses_oc_1", "time": { "busy": 40, "idle": 50 }, "location": { "directory": "D:/my-opencode-proj" } }] }),
        );
        assert_eq!(api_ses.agent_status, "idle");

        api_ses.agent_status = "blocked".to_string();
        apply_api_session_telemetry(
            &mut api_ses,
            "D:/my-opencode-proj",
            &[],
            &json!({ "data": [{ "id": "ses_oc_1", "time": { "created": 10, "updated": 20 }, "location": { "directory": "D:/my-opencode-proj" } }] }),
        );
        assert_eq!(
            api_ses.agent_status, "blocked",
            "Sin busy/idle/archived en /api/session debe preservar estado previo"
        );

        // 4. Pi settings.json defaultThinkingLevel loads even when .jsonl already has a model message
        let pi_agent_dir = tmp.path().join(".pi");
        let pi_sess_dir = pi_agent_dir.join("sessions").join("proj");
        std::fs::create_dir_all(&pi_sess_dir).unwrap();
        std::fs::write(
            pi_agent_dir.join("settings.json"),
            r#"{"defaultModel":"claude-sonnet-4","defaultThinkingLevel":"high"}"#,
        )
        .unwrap();
        let jsonl_path = pi_sess_dir.join("s1.jsonl");
        std::fs::write(
            &jsonl_path,
            "{\"type\":\"model_change\",\"provider\":\"anthropic\",\"modelId\":\"claude-opus-4-6\"}\n",
        )
        .unwrap();
        hudr2::pi::clear_pi_tail_cache();
        let pi_ses = read_pi_session_file(&jsonl_path, &[], "idle").unwrap();
        assert_eq!(pi_ses.model_short, "claude-opus-4-6");
        assert_eq!(
            pi_ses.thinking_level.as_deref(),
            Some("high"),
            "defaultThinkingLevel debe cargarse si .jsonl ya tiene modelo sin thinking_level_change"
        );

        // 5. apply_pane_metadata_tokens honors tokens["agent_status"]
        let mut meta_ses = AgentSession {
            agent_status: "idle".to_string(),
            ..Default::default()
        };
        let mut meta_tokens = HashMap::new();
        meta_tokens.insert("agent_status".to_string(), "blocked".to_string());
        apply_pane_metadata_tokens(&mut meta_ses, &meta_tokens, &[]);
        assert_eq!(meta_ses.agent_status, "blocked");

        // 6. HerdrClient::build_subscribe_payload subscribes to pane.agent_status_changed without pane_id lock-in
        let sub_payload = hudr2::herdr::HerdrClient::build_subscribe_payload();
        let subs = sub_payload["params"]["subscriptions"]
            .as_array()
            .expect("subscriptions debe ser un arreglo");
        let status_sub = subs
            .iter()
            .find(|s| s.get("type").and_then(|v| v.as_str()) == Some("pane.agent_status_changed"))
            .expect("debe incluir pane.agent_status_changed");
        assert!(
            status_sub.get("pane_id").is_none(),
            "la suscripción de estado no debe restringirse a HERDR_PANE_ID"
        );
    }

    #[test]
    fn test_contexto_card_responsive_snew_zero_limit_and_theme_colors() {
        let mut state = AppState::new();
        state.collapsed_cards[1] = false;

        // 1. context_limit = 0 debe mostrar "--" y 0.0% (no "0.0k" ni % explotado)
        state.snapshot.agent_session.context_limit = 0;
        state.snapshot.agent_session.active_turn_tokens = 15_000;
        let out_zero = ui::render_screen(&state.snapshot, &state.collapsed_cards, None, 48);
        let ctx_zero_b = out_zero
            .bounds
            .iter()
            .find(|b| b.id == "contexto")
            .unwrap();
        let ctx_zero = ui::strip_ansi(
            &out_zero.lines[ctx_zero_b.start_line..=ctx_zero_b.end_line].join("\n"),
        );
        assert!(
            ctx_zero.contains("15.0k / --") && ctx_zero.contains("0.0%"),
            "context_limit=0 debe renderizar '15.0k / --' y '0.0%':\n{ctx_zero}"
        );

        // 2. Anchos reales 32..=60 con 85% Saturado: nunca excede ancho y preserva [/snew] + aviso completo
        state.snapshot.agent_session.context_limit = 100_000;
        state.snapshot.agent_session.active_turn_tokens = 85_000;
        for (w, expected_notice) in [
            (32usize, "[aviso] Usa /snew (handover)"),
            (38usize, "[aviso] Usa /snew (handover)"),
            (42usize, "[aviso] Usa /snew (handover)"),
            (48usize, "[aviso] Sesion madura: usa /snew (handover)"),
            (60usize, "[aviso] Sesion madura: usa /snew para handover limpio"),
        ] {
            let out = ui::render_screen_with_diff_and_theme(
                &state.snapshot,
                &state.collapsed_cards,
                None,
                None,
                &[],
                &state.hidden_cards,
                w,
                &hudr2::theme::HERDR_CATPPUCCIN_LATTE,
            );
            for line in &out.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let ctx_b = out.bounds.iter().find(|b| b.id == "contexto").unwrap();
            let ctx_raw = out.lines[ctx_b.start_line..=ctx_b.end_line].join("\n");
            let ctx_clean = ui::strip_ansi(&ctx_raw);
            assert!(
                ctx_clean.contains("[/snew]"),
                "ancho {w} debe conservar badge [/snew]:\n{ctx_clean}"
            );
            assert!(
                ctx_clean.contains(expected_notice),
                "ancho {w} debe mostrar aviso completo '{expected_notice}':\n{ctx_clean}"
            );
            // 3. Respeta colores del tema activo (Catppuccin Latte) en vez de constantes oscuras hardcodeadas
            assert!(
                ctx_raw.contains(hudr2::theme::HERDR_CATPPUCCIN_LATTE.coral),
                "Contexto debe usar theme.coral en Saturado"
            );
            assert!(
                !ctx_raw.contains(hudr2::config::CORAL),
                "Contexto no debe usar config::CORAL hardcodeado con tema Catppuccin Latte"
            );
            assert!(
                !ctx_raw.contains(hudr2::config::TEXT_PRIMARY),
                "Contexto no debe usar config::TEXT_PRIMARY hardcodeado con tema Catppuccin Latte"
            );
        }
    }

    #[test]
    fn test_contexto_opencode_and_pi_telemetry_accuracy() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::AgentSession;
        use hudr2::opencode::{
            apply_api_session_telemetry, clear_message_stats_cache, read_opencode_session,
        };
        use hudr2::pi::{
            apply_pane_metadata_tokens, clear_pi_tail_cache, read_pi_session_file,
            try_read_pi_session,
        };
        use rusqlite::Connection;
        use serde_json::json;
        use std::collections::HashMap;
        use std::io::Write;

        struct EnvGuard {
            prev_db: Option<String>,
            prev_cfg: Option<String>,
            prev_pi: Option<String>,
        }
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                unsafe {
                    if let Some(ref v) = self.prev_db {
                        std::env::set_var("OPENCODE_DB_PATH", v);
                    } else {
                        std::env::remove_var("OPENCODE_DB_PATH");
                    }
                    if let Some(ref v) = self.prev_cfg {
                        std::env::set_var("OPENCODE_CONFIG_PATH", v);
                    } else {
                        std::env::remove_var("OPENCODE_CONFIG_PATH");
                    }
                    if let Some(ref v) = self.prev_pi {
                        std::env::set_var("PI_SESSION_PATH", v);
                    } else {
                        std::env::remove_var("PI_SESSION_PATH");
                    }
                }
            }
        }
        let _env = EnvGuard {
            prev_db: std::env::var("OPENCODE_DB_PATH").ok(),
            prev_cfg: std::env::var("OPENCODE_CONFIG_PATH").ok(),
            prev_pi: std::env::var("PI_SESSION_PATH").ok(),
        };

        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let proj_str = proj_dir.to_string_lossy().to_string();

        // 1. OpenCode opencode.json limit.context resolution
        let oc_cfg_path = tmp.path().join("opencode.json");
        std::fs::write(
            &oc_cfg_path,
            r#"{
                "provider": {
                    "cpamc": {
                        "models": {
                            "cuenta4/claude-sonnet-4": { "limit": { "context": 200000 } }
                        }
                    }
                }
            }"#,
        )
        .unwrap();
        unsafe {
            std::env::set_var("OPENCODE_CONFIG_PATH", oc_cfg_path.to_str().unwrap());
            std::env::remove_var("PI_SESSION_PATH");
        }
        assert_eq!(
            hudr2::opencode::resolve_opencode_context_limit(
                &proj_str,
                "cpamc/cuenta4/claude-sonnet-4"
            ),
            200_000
        );

        // 2. OpenCode /api/session cost/reasoning/active_turn_tokens preservation + configured context_limit
        let mut ses_api = AgentSession {
            session_id: Some("ses_1".to_string()),
            cost: 0.25,
            tokens_output: 2000,
            active_turn_tokens: 40_000,
            ..Default::default()
        };
        apply_api_session_telemetry(
            &mut ses_api,
            &proj_str,
            &[],
            &json!({
                "data": [{
                    "id": "ses_1",
                    "model": { "providerID": "cpamc", "id": "cuenta4/claude-sonnet-4" },
                    "cost": 0.0,
                    "tokens": { "input": 5000, "output": 1500 },
                    "location": { "directory": proj_str }
                }]
            }),
        );
        assert_eq!(
            ses_api.context_limit, 200_000,
            "OpenCode debe respetar limit.context de opencode.json"
        );
        assert!(
            (ses_api.cost - 0.25).abs() < 1e-6,
            "/api/session cost=0.0 no debe borrar costo estimado previo (got {})",
            ses_api.cost
        );
        assert_eq!(
            ses_api.tokens_output, 2000,
            "/api/session output sin reasoning no debe encoger tokens_output con reasoning"
        );

        // New session via /api/session with active_turn_tokens == 0 hydrates active_turn_tokens from API tokens
        let mut ses_new = AgentSession {
            session_id: Some("ses_old".to_string()),
            ..Default::default()
        };
        apply_api_session_telemetry(
            &mut ses_new,
            &proj_str,
            &[],
            &json!({
                "data": [{
                    "id": "ses_2",
                    "model": { "providerID": "cpamc", "id": "cuenta4/claude-sonnet-4" },
                    "cost": 0.12,
                    "tokens": { "input": 1000, "output": 200, "reasoning": 50, "cache": { "read": 9000, "write": 100 } },
                    "location": { "directory": proj_str }
                }]
            }),
        );
        assert_eq!(ses_new.active_turn_tokens, 10_350);

        // 3. OpenCode part (step-finish) newer than historical message
        let db_path = tmp.path().join("opencode.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE session (
                id TEXT PRIMARY KEY, directory TEXT, title TEXT,
                time_created INTEGER, time_updated INTEGER, time_archived INTEGER
            );
            CREATE TABLE message (
                id TEXT PRIMARY KEY, session_id TEXT,
                time_created INTEGER, time_updated INTEGER, data TEXT
            );
            CREATE TABLE part (
                id TEXT PRIMARY KEY, message_id TEXT, session_id TEXT,
                time_created INTEGER, time_updated INTEGER, data TEXT
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO session VALUES ('ses_part_win', ?, 'Live Turn', 10, 300, NULL)",
            [&proj_str],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO message VALUES ('m1', 'ses_part_win', 100, 100, ?)",
            [r#"{"id":"m1","role":"assistant","providerID":"cpamc","modelID":"cuenta4/claude-sonnet-4","tokens":{"input":18000,"output":2000}}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO message VALUES ('m2', 'ses_part_win', 200, 200, ?)",
            [r#"{"id":"m2","role":"assistant","providerID":"cpamc","modelID":"cuenta4/claude-sonnet-4","tokens":{"input":0,"output":0}}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO part VALUES ('p1', 'm2', 'ses_part_win', 205, 205, ?)",
            [r#"{"type":"step-finish","tokens":{"input":30000,"output":5000}}"#],
        )
        .unwrap();
        drop(conn);

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }
        clear_message_stats_cache();
        let panes = vec![HerdrPane {
            pane_id: "oc:p1".to_string(),
            cwd: Some(proj_str.clone()),
            agent: Some("opencode".to_string()),
            agent_status: Some("working".to_string()),
            ..Default::default()
        }];
        let oc_ses = read_opencode_session(&proj_str, &panes, &[], None, None);
        assert_eq!(
            oc_ses.active_turn_tokens, 35_000,
            "part step-finish más reciente (205) debe ganar sobre message histórico (100)"
        );
        assert_eq!(oc_ses.context_limit, 200_000);

        // 4. Pi: sin-modelo stability across 2 reads, totalTokens: 0 preservation, cost fallback
        clear_pi_tail_cache();
        let pi_dir = tmp.path().join(".pi").join("agent");
        let pi_ses_dir = pi_dir.join("sessions").join("proj");
        std::fs::create_dir_all(&pi_ses_dir).unwrap();
        let empty_jsonl = pi_ses_dir.join("empty.jsonl");
        std::fs::write(&empty_jsonl, "").unwrap();
        let p_empty1 = read_pi_session_file(&empty_jsonl, &[], "idle").unwrap();
        let p_empty2 = read_pi_session_file(&empty_jsonl, &[], "idle").unwrap();
        assert_eq!(p_empty1.context_limit, 200_000);
        assert_eq!(
            p_empty2.context_limit, 200_000,
            "sin-modelo no debe mutar context_limit a 1M en la 2da lectura"
        );

        let s1_jsonl = pi_ses_dir.join("s1.jsonl");
        {
            let mut f = std::fs::File::create(&s1_jsonl).unwrap();
            writeln!(
                f,
                r#"{{"type":"message","message":{{"role":"assistant","model":"claude-sonnet-4","provider":"anthropic","usage":{{"input":40000,"output":5000,"totalTokens":45000,"cost":{{"total":0.0}}}}}}}}"#
            )
            .unwrap();
            writeln!(
                f,
                r#"{{"type":"message","message":{{"role":"assistant","model":"claude-sonnet-4","provider":"anthropic","usage":{{"input":0,"output":0,"totalTokens":0,"cost":{{"total":0.0}}}}}}}}"#
            )
            .unwrap();
        }
        let s1_ses = read_pi_session_file(&s1_jsonl, &[], "working").unwrap();
        assert_eq!(
            s1_ses.active_turn_tokens, 45_000,
            "totalTokens=0 en turno abortado no debe borrar active_turn_tokens previo"
        );
        assert!(
            s1_ses.cost > 0.0,
            "Pi debe estimar costo positivo cuando usage.cost.total == 0 y hay tokens"
        );

        // 5. apply_pane_metadata_tokens: profile resolves context_limit (128k), ctx_pct updates post-compaction & ignores NaN/-1
        let mut meta_ses = AgentSession {
            context_limit: 200_000,
            active_turn_tokens: 100_000,
            ..Default::default()
        };
        let mut tokens = HashMap::new();
        tokens.insert("profile".to_string(), "qwen-2.5-coder".to_string());
        tokens.insert("ctx_pct".to_string(), "25".to_string());
        apply_pane_metadata_tokens(&mut meta_ses, &tokens, &[]);
        assert_eq!(meta_ses.context_limit, 128_000);
        assert_eq!(meta_ses.active_turn_tokens, 32_000);

        let mut bad_tokens = HashMap::new();
        bad_tokens.insert("ctx_pct".to_string(), "NaN".to_string());
        apply_pane_metadata_tokens(&mut meta_ses, &bad_tokens, &[]);
        assert_eq!(meta_ses.active_turn_tokens, 32_000);
        bad_tokens.insert("ctx_pct".to_string(), "-5".to_string());
        apply_pane_metadata_tokens(&mut meta_ses, &bad_tokens, &[]);
        assert_eq!(meta_ses.active_turn_tokens, 32_000);

        // 6. Concurrent Pi panes in same dir: Pane A must not hijack s2.jsonl claimed by Pane B,
        // while unclaimed s3.jsonl (from /new) still advances Pane A.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let s2_jsonl = pi_ses_dir.join("s2.jsonl");
        std::fs::write(
            &s2_jsonl,
            r#"{"type":"model_change","provider":"anthropic","modelId":"claude-opus-4-6"}"#,
        )
        .unwrap();
        let pane_a = HerdrPane {
            pane_id: "tab_a:p1".to_string(),
            tab_id: Some("tab_a".to_string()),
            cwd: Some(proj_str.clone()),
            agent: Some("pi".to_string()),
            agent_status: Some("working".to_string()),
            agent_session_id: Some(s1_jsonl.to_string_lossy().to_string()),
            ..Default::default()
        };
        let pane_b = HerdrPane {
            pane_id: "tab_b:p1".to_string(),
            tab_id: Some("tab_b".to_string()),
            cwd: Some(proj_str.clone()),
            agent: Some("pi".to_string()),
            agent_status: Some("idle".to_string()),
            agent_session_id: Some(s2_jsonl.to_string_lossy().to_string()),
            ..Default::default()
        };
        let (chosen_a, ses_a) = try_read_pi_session(
            &proj_str,
            &[pane_a.clone(), pane_b.clone()],
            &[],
            Some("tab_a:hud"),
            Some("tab_a"),
        )
        .unwrap();
        assert_eq!(
            chosen_a, s1_jsonl,
            "Pane A no debe secuestrar s2.jsonl reclamado por Pane B"
        );
        assert_eq!(ses_a.active_turn_tokens, 45_000);

        std::thread::sleep(std::time::Duration::from_millis(30));
        let s3_jsonl = pi_ses_dir.join("s3.jsonl");
        std::fs::write(
            &s3_jsonl,
            "{\"type\":\"model_change\",\"provider\":\"anthropic\",\"modelId\":\"claude-haiku-4-5\"}\n",
        )
        .unwrap();
        let (chosen_after_new, ses_after_new) = try_read_pi_session(
            &proj_str,
            &[pane_a, pane_b],
            &[],
            Some("tab_a:hud"),
            Some("tab_a"),
        )
        .unwrap();
        assert_eq!(
            chosen_after_new, s3_jsonl,
            "Archivo s3.jsonl nuevo sin reclamar por otros panes (tras /new) debe seguir siendo detectado"
        );
        assert_eq!(ses_after_new.model_short, "claude-haiku-4-5");
    }

    #[test]
    fn test_mcp_card_tab1_flash_notice_scrolled_click_and_narrow_widths() {
        use hudr2::models::{McpConfigShape, McpScope, McpServer};
        use hudr2::state::ActiveTab;

        let mut state = AppState::new();
        state.active_tab = ActiveTab::Sesion;
        state.snapshot.mcps = vec![
            McpServer {
                name: "chrome-devtools-mcp".to_string(),
                mcp_type: "local".to_string(),
                enabled: true,
                scope: McpScope::Global,
                shape: McpConfigShape::Servers,
                source: "opencode.json".to_string(),
            },
            McpServer {
                name: "open-design".to_string(),
                mcp_type: "local".to_string(),
                enabled: false,
                scope: McpScope::Global,
                shape: McpConfigShape::Servers,
                source: "opencode.json".to_string(),
            },
            McpServer {
                name: "pi-tool".to_string(),
                mcp_type: "remote".to_string(),
                enabled: true,
                scope: McpScope::Agent,
                shape: McpConfigShape::AgentHost,
                source: "mcp.json".to_string(),
            },
        ];

        // 1. Scrolled handle_tab_click must NOT hijack clicks at row (1 + scroll_offset)
        let out_tab = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            Some("Error: El archivo no es JSON estricto"),
            None,
            &[],
            &state.hidden_cards,
            48,
            &hudr2::theme::HERDR_CATPPUCCIN_LATTE,
            Some(ActiveTab::Sesion),
        );
        state.tab_bounds = out_tab.tab_bounds.clone();
        state.card_bounds = out_tab.bounds.clone();

        let cod_tab = state
            .tab_bounds
            .iter()
            .find(|tb| tb.tab == ActiveTab::Codigo)
            .expect("tab_bounds debe incluir Codigo");
        let click_col = (cod_tab.col_start + cod_tab.col_end) / 2;

        assert_eq!(
            state.handle_tab_click(click_col, 1 + 4, 4),
            None,
            "Con scroll_offset=4, clic en fila de pantalla 5 no debe secuestrar cambio de pestaña"
        );
        assert_eq!(state.active_tab, ActiveTab::Sesion);

        assert_eq!(
            state.handle_tab_click(click_col, 0, 1),
            Some(ActiveTab::Codigo),
            "Con scroll_offset=1, clic en fila de pantalla 0 (tb.line=1) debe cambiar a Codigo"
        );
        state.active_tab = ActiveTab::Sesion;

        // 2. Tab 1 flash_notice visibility & error coral theme styling (never in line 0 header)
        let tab_raw = out_tab.lines.join("\n");
        let tab_clean = ui::strip_ansi(&tab_raw);
        assert!(
            !ui::strip_ansi(&out_tab.lines[0]).contains("Error:"),
            "Line 0 header nunca debe contener flash_notice"
        );
        assert!(
            tab_clean.contains("Error: El archivo no es JSON estricto"),
            "flash_notice debe ser visible en Tab 1 (Sesion):\n{tab_clean}"
        );
        assert!(
            tab_raw.contains(hudr2::theme::HERDR_CATPPUCCIN_LATTE.coral),
            "Error flash_notice debe renderizarse con theme.coral"
        );

        // 3. Narrow widths 32..=48 preserve action buttons, clean headers, and Catppuccin Latte theme
        for w in [32usize, 36, 42, 48] {
            let out_w = ui::render_screen_tabbed(
                &state.snapshot,
                &state.collapsed_cards,
                None,
                None,
                &[],
                &state.hidden_cards,
                w,
                &hudr2::theme::HERDR_CATPPUCCIN_LATTE,
                Some(ActiveTab::Sesion),
            );
            for line in &out_w.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let mcp_bounds: Vec<_> = out_w.bounds.iter().filter(|b| b.id == "mcp").collect();
            let card_b = mcp_bounds.last().unwrap();
            let mcp_raw = out_w.lines[card_b.start_line..=card_b.end_line].join("\n");
            let mcp_clean = ui::strip_ansi(&mcp_raw);
            assert!(
                !mcp_clean.contains("deshabilita "),
                "Cabecera MCP no debe truncarse a mitad de palabra en ancho {w}:\n{mcp_clean}"
            );
            if w >= 36 {
                assert!(
                    mcp_clean.contains("[apagar]") && mcp_clean.contains("[encender]"),
                    "Botones MCP [apagar]/[encender] deben quedar intactos en ancho {w}:\n{mcp_clean}"
                );
            } else {
                assert!(
                    mcp_clean.contains("[off]") && mcp_clean.contains("[on]"),
                    "Botones compactos [off]/[on] deben quedar intactos en ancho {w}:\n{mcp_clean}"
                );
            }
            assert!(
                mcp_raw.contains(hudr2::theme::HERDR_CATPPUCCIN_LATTE.mint)
                    && !mcp_raw.contains(hudr2::config::MINT)
                    && !mcp_raw.contains(hudr2::config::TEXT_PRIMARY),
                "Card MCP debe respetar el tema activo Catppuccin Latte en ancho {w}"
            );
        }

        // 4. Empty MCP list shows informative empty-state row
        let mut empty_state = AppState::new();
        let out_empty = ui::render_screen_tabbed(
            &empty_state.snapshot,
            &empty_state.collapsed_cards,
            None,
            None,
            &[],
            &empty_state.hidden_cards,
            48,
            &hudr2::theme::LINEAR_STUDIO,
            Some(ActiveTab::Sesion),
        );
        let empty_clean = ui::strip_ansi(&out_empty.lines.join("\n"));
        assert!(
            empty_clean.contains("Sin servidores MCP configurados"),
            "MCP vacío debe mostrar mensaje informativo:\n{empty_clean}"
        );
        empty_state.active_tab = ActiveTab::Sesion;
    }

    #[test]
    fn test_mcp_v2_precedence_project_over_config_dir_relative_scope_dup_keys_and_crlf() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::models::{McpConfigShape, McpScope};
        use hudr2::tree::{read_mcp_servers, set_mcp_enabled};

        struct EnvGuard {
            prev_cfg_path: Option<String>,
            prev_cfg_dir: Option<String>,
            prev_pi_dir: Option<String>,
        }
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                unsafe {
                    if let Some(ref v) = self.prev_cfg_path {
                        std::env::set_var("OPENCODE_CONFIG_PATH", v);
                    } else {
                        std::env::remove_var("OPENCODE_CONFIG_PATH");
                    }
                    if let Some(ref v) = self.prev_cfg_dir {
                        std::env::set_var("OPENCODE_CONFIG_DIR", v);
                    } else {
                        std::env::remove_var("OPENCODE_CONFIG_DIR");
                    }
                    if let Some(ref v) = self.prev_pi_dir {
                        std::env::set_var("PI_AGENT_DIR", v);
                    } else {
                        std::env::remove_var("PI_AGENT_DIR");
                    }
                }
            }
        }
        let _env = EnvGuard {
            prev_cfg_path: std::env::var("OPENCODE_CONFIG_PATH").ok(),
            prev_cfg_dir: std::env::var("OPENCODE_CONFIG_DIR").ok(),
            prev_pi_dir: std::env::var("PI_AGENT_DIR").ok(),
        };

        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        let cfg_dir = tmp.path().join("cfg_dir");
        let pi_dir = tmp.path().join("pi_empty");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(&pi_dir).unwrap();
        unsafe {
            std::env::remove_var("OPENCODE_CONFIG_PATH");
            std::env::set_var("OPENCODE_CONFIG_DIR", cfg_dir.to_str().unwrap());
            std::env::set_var("PI_AGENT_DIR", pi_dir.to_str().unwrap());
        }

        // 1. V2 (mcp.servers) beats V1 (mcp.<name>) regardless of alphabetical order ('alpha' < 'servers' < 'zeta')
        let proj_cfg = proj.join("opencode.json");
        std::fs::write(
            &proj_cfg,
            r#"{
  "mcp": {
    "alpha": { "type": "local", "enabled": true },
    "zeta": { "type": "local", "enabled": true },
    "servers": {
      "alpha": { "type": "local", "disabled": true },
      "zeta": { "type": "local", "disabled": true }
    }
  }
}"#,
        )
        .unwrap();
        // 2. Global OPENCODE_CONFIG_DIR defines alpha as enabled=true; project must win
        std::fs::write(
            cfg_dir.join("opencode.json"),
            r#"{
  "mcp": {
    "servers": {
      "alpha": { "type": "local", "disabled": false },
      "global_only": { "type": "remote", "disabled": false }
    }
  }
}"#,
        )
        .unwrap();

        let mcps = read_mcp_servers(proj.to_str().unwrap());
        let alpha = mcps.iter().find(|m| m.name == "alpha").unwrap();
        let zeta = mcps.iter().find(|m| m.name == "zeta").unwrap();
        assert_eq!(alpha.shape, McpConfigShape::Servers);
        assert_eq!(zeta.shape, McpConfigShape::Servers);
        assert!(
            !alpha.enabled && !zeta.enabled,
            "V2 mcp.servers debe ganar sobre V1 Legacy sin depender del orden alfabético"
        );
        assert_eq!(
            alpha.scope,
            McpScope::Project,
            "opencode.json del proyecto debe tener prioridad sobre OPENCODE_CONFIG_DIR"
        );

        // 3. Duplicate JSON control keys: serde_json evaluates the LAST occurrence -> set_mcp_enabled updates last
        let dup_cfg = tmp.path().join("dup.json");
        std::fs::write(
            &dup_cfg,
            r#"{"mcp":{"servers":{"dup":{"type":"local","disabled":false,"disabled":true}}}}"#,
        )
        .unwrap();
        unsafe {
            std::env::set_var("OPENCODE_CONFIG_PATH", dup_cfg.to_str().unwrap());
        }
        let dup_before = read_mcp_servers(proj.to_str().unwrap());
        let dup_entry = dup_before.iter().find(|m| m.name == "dup").unwrap();
        assert!(!dup_entry.enabled);
        let changed = set_mcp_enabled(
            dup_cfg.to_str().unwrap(),
            "dup",
            McpConfigShape::Servers,
            true,
        )
        .expect("set_mcp_enabled debe editar clave duplicada sin no-op");
        assert!(changed);
        let dup_after = read_mcp_servers(proj.to_str().unwrap());
        assert!(dup_after.iter().find(|m| m.name == "dup").unwrap().enabled);

        // 4. CRLF multiline preservation when inserting disabled field
        let crlf_cfg = tmp.path().join("crlf.json");
        let crlf_content = "{\r\n  \"mcp\": {\r\n    \"servers\": {\r\n      \"srv\": {\r\n        \"type\": \"local\"\r\n      }\r\n    }\r\n  }\r\n}\r\n";
        std::fs::write(&crlf_cfg, crlf_content).unwrap();
        let inserted = set_mcp_enabled(
            crlf_cfg.to_str().unwrap(),
            "srv",
            McpConfigShape::Servers,
            false,
        )
        .unwrap();
        assert!(inserted);
        let edited_crlf = std::fs::read_to_string(&crlf_cfg).unwrap();
        assert!(edited_crlf.contains("\r\n"));
        assert!(
            !edited_crlf.replace("\r\n", "").contains('\n'),
            "Archivo CRLF no debe mezclar saltos LF sueltos al insertar campo de control:\n{edited_crlf:?}"
        );
    }

    #[test]
    fn test_read_project_tree_fair_budget_and_symlink_classification() {
        use hudr2::tree::read_project_tree;

        let tmp = tempfile::tempdir().unwrap();
        let big_dir = tmp.path().join("a-big-dir");
        std::fs::create_dir(&big_dir).unwrap();
        for index in 0..2100 {
            std::fs::write(big_dir.join(format!("f-{index:04}.txt")), b"").unwrap();
        }

        let small_dir = tmp.path().join("z-small-dir");
        std::fs::create_dir(&small_dir).unwrap();
        for name in ["one.rs", "two.rs", "three.rs"] {
            std::fs::write(small_dir.join(name), b"").unwrap();
        }

        let root_file = tmp.path().join("root.txt");
        std::fs::write(&root_file, b"ok").unwrap();

        let link_dir = tmp.path().join("j-link-dir");
        #[cfg(target_os = "windows")]
        let link_created = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                link_dir.to_str().unwrap(),
                small_dir.to_str().unwrap(),
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        #[cfg(not(target_os = "windows"))]
        let link_created = std::os::unix::fs::symlink(&small_dir, &link_dir).is_ok();

        let tree_data = read_project_tree(tmp.path().to_str().unwrap());
        let root_names: Vec<_> = tree_data.tree.iter().map(|n| n.name.as_str()).collect();

        assert!(
            root_names.contains(&"a-big-dir"),
            "La raíz debe incluir a-big-dir: {root_names:?}"
        );
        assert!(
            root_names.contains(&"z-small-dir"),
            "a-big-dir no debe acaparar el presupuesto y ocultar z-small-dir: {root_names:?}"
        );
        assert!(
            root_names.contains(&"root.txt"),
            "a-big-dir no debe ocultar archivos raíz como root.txt: {root_names:?}"
        );

        let small_node = tree_data
            .tree
            .iter()
            .find(|n| n.name == "z-small-dir")
            .expect("z-small-dir debe existir en la raíz");
        let small_children: Vec<_> = small_node.children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            small_children,
            vec!["one.rs", "three.rs", "two.rs"],
            "z-small-dir debe conservar sus 3 hijos pese a a-big-dir"
        );

        assert!(
            tree_data.total_dirs + tree_data.total_files <= 2000,
            "El árbol total debe respetar el presupuesto máximo de 2000 entradas (obtuvo dirs={}, files={})",
            tree_data.total_dirs,
            tree_data.total_files
        );

        if link_created {
            let big_node = tree_data
                .tree
                .iter()
                .find(|n| n.name == "a-big-dir")
                .expect("a-big-dir debe existir en la raíz");
            let link_node = tree_data
                .tree
                .iter()
                .find(|n| n.name == "j-link-dir")
                .expect("j-link-dir debe listarse sin quedar oculto por a-big-dir");
            assert!(
                link_node.is_dir,
                "Una junction/symlink a carpeta debe clasificarse como is_dir = true, no como archivo"
            );
            assert!(
                link_node.children.is_empty(),
                "Una junction/symlink a carpeta no debe recorrerse recursivamente"
            );
            assert_eq!(
                tree_data.total_dirs, 3,
                "a-big-dir, j-link-dir y z-small-dir deben contarse como exactamente 3 directorios"
            );
            assert_eq!(
                tree_data.total_files,
                1 + big_node.children.len() + small_node.children.len(),
                "Una junction/symlink a carpeta no debe contarse en total_files"
            );
        }
    }

    #[test]
    fn test_project_tree_visibility_skip_and_open_folder_validation() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let sample_file = tmp.path().join("sample.txt");
        std::fs::write(&sample_file, b"hello").unwrap();

        let mut state = AppState::new();
        state.tabbed = true;
        state.active_tab = hudr2::state::ActiveTab::Sesion;
        state.collapsed_cards[2] = false;
        assert!(!state.is_project_tree_visible());

        state.active_tab = hudr2::state::ActiveTab::Codigo;
        assert!(state.is_project_tree_visible());

        state.collapsed_cards[2] = true;
        assert!(!state.is_project_tree_visible());
        state.collapsed_cards[2] = false;

        state.toggle_card_visibility("proyecto");
        assert!(!state.is_project_tree_visible());
        state.toggle_card_visibility("proyecto");
        assert!(state.is_project_tree_visible());

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let sentinel_tree = hudr2::models::ProjectTreeData {
                root_path: "sentinel_tree".to_string(),
                total_dirs: 1,
                total_files: 1,
                tree: Vec::new(),
            };
            let app_state = std::sync::Arc::new(tokio::sync::RwLock::new(AppState::new()));
            {
                let mut st = app_state.write().await;
                st.tabbed = true;
                st.active_tab = hudr2::state::ActiveTab::Sesion;
                st.collapsed_cards[2] = false;
                st.snapshot.project_dir = tmp.path().to_string_lossy().to_string();
                st.snapshot.tree = sentinel_tree.clone();
            }

            hudr2::app::refresh_all(&app_state).await;
            {
                let st = app_state.read().await;
                assert_eq!(
                    st.snapshot.tree, sentinel_tree,
                    "En pestaña inactiva Sesion, read_project_tree debe omitirse"
                );
            }

            {
                let mut st = app_state.write().await;
                st.active_tab = hudr2::state::ActiveTab::Codigo;
                st.hidden_cards.insert("proyecto".to_string());
            }
            hudr2::app::refresh_all(&app_state).await;
            {
                let st = app_state.read().await;
                assert_eq!(
                    st.snapshot.tree, sentinel_tree,
                    "Con proyecto oculto en Personalizar, read_project_tree debe omitirse"
                );
            }

            {
                let mut st = app_state.write().await;
                st.hidden_cards.remove("proyecto");
            }
            hudr2::app::refresh_all(&app_state).await;
            {
                let st = app_state.read().await;
                assert!(
                    st.snapshot.tree.tree.iter().any(|n| n.name == "sample.txt"),
                    "Al quedar visible en 2:Cód, refresh_all debe escanear el árbol real"
                );
            }
        });

        let valid_dir = hudr2::app::resolve_openable_folder(tmp.path().to_str().unwrap())
            .expect("Directorio existente debe resolver");
        assert!(valid_dir.is_dir());
        #[cfg(target_os = "windows")]
        assert!(
            !valid_dir.to_string_lossy().starts_with(r"\\?\"),
            "Ruta resuelta en Windows no debe conservar prefijo verbatim \\\\?\\"
        );

        let err_file = hudr2::app::resolve_openable_folder(sample_file.to_str().unwrap());
        assert!(
            err_file.is_err(),
            "Un archivo regular nunca debe aceptarse como carpeta para abrir en explorador"
        );

        let missing = tmp.path().join("no_existe");
        assert!(hudr2::app::resolve_openable_folder(missing.to_str().unwrap()).is_err());
    }

    #[test]
    fn test_proyecto_card_uses_active_theme_and_empty_state() {
        use hudr2::models::{ProjectTreeData, TreeNode};
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;

        let mut state = AppState::new();
        state.tabbed = true;
        state.active_tab = hudr2::state::ActiveTab::Codigo;
        state.collapsed_cards[2] = false;
        state.snapshot.project_dir = "D:/work/mi_app".to_string();
        state.snapshot.tree = ProjectTreeData {
            root_path: "D:/work/mi_app".to_string(),
            total_dirs: 1,
            total_files: 1,
            tree: vec![
                TreeNode {
                    name: "src".to_string(),
                    is_dir: true,
                    children: Vec::new(),
                },
                TreeNode {
                    name: "Cargo.toml".to_string(),
                    is_dir: false,
                    children: Vec::new(),
                },
            ],
        };

        let render_narrow = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            32,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(hudr2::state::ActiveTab::Codigo),
        );
        let raw_narrow = render_narrow.lines.join("\n");
        let clean_narrow = ui::strip_ansi(&raw_narrow);
        assert!(
            clean_narrow.contains("[abrir en PC ->]"),
            "Botón [abrir en PC ->] debe mantenerse íntegro a 32 cols:\n{clean_narrow}"
        );
        assert!(
            raw_narrow.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                && raw_narrow.contains(HERDR_TOKYO_NIGHT_DAY.cyan),
            "Card Proyecto debe usar theme.mint y theme.cyan activos en lugar de constantes oscuras"
        );
        let dir_line = render_narrow
            .lines
            .iter()
            .find(|l| ui::strip_ansi(l).contains("> / src/"))
            .expect("Debe renderizar directorio src");
        assert!(
            dir_line.contains(HERDR_TOKYO_NIGHT_DAY.text_primary),
            "Nombre de carpeta debe usar theme.text_primary activo: {dir_line}"
        );

        state.snapshot.tree = ProjectTreeData {
            root_path: "D:/work/mi_app".to_string(),
            total_dirs: 0,
            total_files: 0,
            tree: Vec::new(),
        };
        for w in [32usize, 48usize] {
            let render_empty = ui::render_screen_tabbed(
                &state.snapshot,
                &state.collapsed_cards,
                None,
                None,
                &[],
                &state.hidden_cards,
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(hudr2::state::ActiveTab::Codigo),
            );
            for line in &render_empty.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea vacía excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let clean_empty = ui::strip_ansi(&render_empty.lines.join("\n"));
            assert!(
                clean_empty.contains("Sin archivos visibles"),
                "Árbol vacío debe mostrar 'Sin archivos visibles' a ancho {w}:\n{clean_empty}"
            );
        }
    }

    fn run_git_fixture(cwd: &std::path::Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(cwd)
            .output()
            .expect("git debe ejecutarse en test");
        assert!(
            out.status.success(),
            "git {:?} falló: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn test_cambios_cross_session_conflicts_repo_identity_and_tracked_preview() {
        use hudr2::git::{
            collect_cross_session_conflicts, is_sensitive_file, read_file_diff_preview,
            read_git_telemetry,
        };

        let root = tempfile::tempdir().unwrap();
        let repo_a = root.path().join("repo_a");
        let repo_a_sub = repo_a.join("sub");
        let repo_a_wt = root.path().join("repo_a_wt");
        let repo_b = root.path().join("repo_b");
        std::fs::create_dir_all(&repo_a_sub).unwrap();
        std::fs::create_dir_all(&repo_b).unwrap();

        // Repo A: committed shared.txt + committed.txt + sub/note.txt
        run_git_fixture(&repo_a, &["init"]);
        std::fs::write(repo_a.join("shared.txt"), "base\n").unwrap();
        std::fs::write(repo_a.join("committed.txt"), "unchanged\n").unwrap();
        std::fs::write(repo_a.join("only_wt.txt"), "base_wt\n").unwrap();
        std::fs::write(repo_a_sub.join("note.txt"), "sub\n").unwrap();
        run_git_fixture(&repo_a, &["add", "."]);
        run_git_fixture(
            &repo_a,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-m",
                "init a",
            ],
        );
        // Real git worktree for Repo A on a separate branch
        run_git_fixture(
            &repo_a,
            &[
                "worktree",
                "add",
                "-b",
                "wt-branch",
                repo_a_wt.to_str().unwrap(),
            ],
        );

        // Unrelated Repo B also modifying shared.txt
        run_git_fixture(&repo_b, &["init"]);
        std::fs::write(repo_b.join("shared.txt"), "base_b\n").unwrap();
        run_git_fixture(&repo_b, &["add", "shared.txt"]);
        run_git_fixture(
            &repo_b,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-m",
                "init b",
            ],
        );

        // Dirty edits: repo_a edits shared.txt; repo_b edits shared.txt; repo_a_sub sees repo_a
        std::fs::write(repo_a.join("shared.txt"), "edited in a\n").unwrap();
        std::fs::write(repo_b.join("shared.txt"), "edited in b\n").unwrap();

        let repo_a_str = repo_a.to_string_lossy().to_string();
        let primary_git = read_git_telemetry(&repo_a_str);

        // 1. Unrelated Repo B + same-checkout subdirectory repo_a/sub MUST NOT trigger conflicts
        let non_conflicting_panes = vec![
            HerdrPane {
                pane_id: "w1:p2".to_string(),
                cwd: Some(repo_b.to_string_lossy().to_string()),
                ..Default::default()
            },
            HerdrPane {
                pane_id: "w1:p3".to_string(),
                cwd: Some(repo_a_sub.to_string_lossy().to_string()),
                ..Default::default()
            },
        ];
        let no_conflicts = collect_cross_session_conflicts(
            &repo_a_str,
            &primary_git.files,
            &non_conflicting_panes,
        );
        assert!(
            no_conflicts.is_empty(),
            "Repositorios distintos o subcarpetas del mismo checkout no deben generar conflictos: {no_conflicts:?}"
        );

        // 2. Separate worktree of Repo A modifying shared.txt and only_wt.txt reports ONLY shared.txt
        std::fs::write(repo_a_wt.join("shared.txt"), "edited in wt\n").unwrap();
        std::fs::write(repo_a_wt.join("only_wt.txt"), "edited only in wt\n").unwrap();
        let wt_panes = vec![HerdrPane {
            pane_id: "w1:p4".to_string(),
            cwd: Some(repo_a_wt.to_string_lossy().to_string()),
            ..Default::default()
        }];
        let wt_conflicts =
            collect_cross_session_conflicts(&repo_a_str, &primary_git.files, &wt_panes);
        assert_eq!(
            wt_conflicts,
            vec!["shared.txt".to_string()],
            "Worktree del mismo repo debe reportar únicamente shared.txt"
        );

        // 3. Tracked unmodified file must NOT dump '@@ archivo nuevo @@'
        let committed_preview = read_file_diff_preview(&repo_a_str, "committed.txt");
        assert_eq!(
            committed_preview,
            vec!["[sin diferencias respecto a HEAD]".to_string()],
            "Un archivo tracked sin diff no debe mostrarse como archivo nuevo: {committed_preview:?}"
        );

        // 4. Tightened is_sensitive_file checks
        for blocked in [
            "secrets/app.yaml",
            "credentials/gcp.json",
            "auths/acc.json",
            "prod.tfvars",
            "terraform.tfstate",
            ".pgpass",
            ".pypirc",
            "app.env",
            "oauth_token.txt",
            "auth-store.json",
            "private_key.txt",
            "api_key.json",
        ] {
            assert!(
                is_sensitive_file(blocked),
                "{blocked} debe bloquearse como archivo sensible"
            );
        }
        for allowed in [
            "src/author.rs",
            "AUTHORS.md",
            "src/tokenizer.rs",
            "src/oauth.rs",
            "src/auth.rs",
        ] {
            assert!(
                !is_sensitive_file(allowed),
                "{allowed} es código/doc normal y no debe bloquearse como sensible"
            );
        }
    }

    #[test]
    fn test_cambios_card_non_git_unique_pend_theme_and_quick_peek_modal_isolation() {
        use hudr2::models::{AgentSession, GitFileChange, GitTelemetry};
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;

        // 1. Non-git workspace renders explicit non-git message and never 'ok limpio' / fake 'main'
        let mut state = AppState::new();
        state.tabbed = true;
        state.active_tab = hudr2::state::ActiveTab::Codigo;
        state.collapsed_cards[7] = false;
        state.snapshot.git = GitTelemetry {
            has_git: false,
            branch: String::new(),
            is_clean: true,
            ..Default::default()
        };
        let non_git_out = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            44,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(hudr2::state::ActiveTab::Codigo),
        );
        let non_git_raw = non_git_out.lines.join("\n");
        let non_git_clean = ui::strip_ansi(&non_git_raw);
        assert!(
            non_git_clean.contains("sin repositorio git"),
            "Sin git debe renderizar 'sin repositorio git':\n{non_git_clean}"
        );
        assert!(
            !non_git_clean.contains("ok limpio"),
            "Sin git no debe mostrar 'ok limpio':\n{non_git_clean}"
        );
        assert!(
            !non_git_clean.contains("main"),
            "Sin git no debe inventar rama 'main':\n{non_git_clean}"
        );

        // 2. MM unique pend, conflict pluralization, narrow-width right protection, inline trailer, and active theme
        state.snapshot.agent_session = AgentSession {
            ..Default::default()
        };
        state.snapshot.agent_session.attributed_changes.files_count = 1;
        state.snapshot.git = GitTelemetry {
            has_git: true,
            branch: "feature/very-long-branch-name".to_string(),
            is_clean: false,
            modified: 1,
            staged: 1,
            untracked: 0,
            lines_added: 0,
            lines_deleted: 0,
            ahead_behind: Some((2, 1)),
            cross_session_conflicts: vec![
                "src/very/deep/nested/module/file_one.rs".to_string(),
                "src/other.rs".to_string(),
            ],
            files: vec![GitFileChange {
                path: "src/very/deep/nested/module/file_one.rs".to_string(),
                status_code: "M".to_string(),
                added: 12,
                deleted: 3,
            }],
            ..Default::default()
        };
        let preview_lines: Vec<String> = (1..=12)
            .map(|i| format!("+added line {i}"))
            .chain(std::iter::once("... (+8 líneas más)".to_string()))
            .collect();

        let render_git = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            Some("src/very/deep/nested/module/file_one.rs"),
            &preview_lines,
            &state.hidden_cards,
            36,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(hudr2::state::ActiveTab::Codigo),
        );
        let raw_git = render_git.lines.join("\n");
        let clean_git = ui::strip_ansi(&raw_git);

        assert!(
            clean_git.contains("! 2 colisiones"),
            "Debe pluralizar '2 colisiones' en cabecera:\n{clean_git}"
        );
        assert!(
            clean_git.contains("[colisión]"),
            "[colisión] no debe truncarse por rutas largas en ancho 36:\n{clean_git}"
        );
        assert!(
            clean_git.contains("1 pend") && !clean_git.contains("2 pend"),
            "MM (staged+modified en 1 archivo) debe mostrar '1 pend', no '2 pend':\n{clean_git}"
        );
        assert!(
            clean_git.contains("+12 -3"),
            "Contadores +12 -3 no deben quedar cortados en ancho 36:\n{clean_git}"
        );
        assert!(
            clean_git.contains("... (+8 líneas más)"),
            "El trailer '... (+8 líneas más)' del diff inline no debe recortarse silenciosamente:\n{clean_git}"
        );
        assert!(
            raw_git.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                && raw_git.contains(HERDR_TOKYO_NIGHT_DAY.coral)
                && raw_git.contains(HERDR_TOKYO_NIGHT_DAY.amber),
            "Tarjeta Cambios debe aplicar el tema activo en lugar de constantes fijas"
        );

        // Check singular '1 colisión' too
        state.snapshot.git.cross_session_conflicts.pop();
        let render_single = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            40,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(hudr2::state::ActiveTab::Codigo),
        );
        assert!(
            ui::strip_ansi(&render_single.lines.join("\n")).contains("! 1 colisión"),
            "Con 1 conflicto debe mostrar singular '! 1 colisión'"
        );

        // 3. Quick Peek overlay isolation (clears tab_bounds, uses active theme, doesn't shrink on max scroll)
        let peek = hudr2::state::QuickPeekState {
            title: "src/git.rs".to_string(),
            lines: (1..=30).map(|i| format!("+line {i}")).collect(),
            scroll: 28, // past total - rows (20)
        };
        let mut base = ui::render_screen_tabbed(
            &state.snapshot,
            &state.collapsed_cards,
            None,
            None,
            &[],
            &state.hidden_cards,
            44,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(hudr2::state::ActiveTab::Codigo),
        );
        assert!(
            !base.tab_bounds.is_empty(),
            "Base con tabbed=true debe exponer tab_bounds"
        );
        ui::apply_quick_peek_overlay_theme(&mut base, &peek, 0, 44, 18, &HERDR_TOKYO_NIGHT_DAY);
        assert!(
            base.tab_bounds.is_empty(),
            "Quick Peek abierto debe limpiar tab_bounds para no filtrar clics a pestañas de fondo"
        );
        let modal_raw = base.lines.join("\n");
        let modal_clean = ui::strip_ansi(&modal_raw);
        assert!(
            modal_clean.contains("Líneas 21-30 de 30") || modal_clean.contains("21 \u{2502}"),
            "El modal debe fijar start al fondo para mantener todas las filas visibles sin encogerse:\n{modal_clean}"
        );
        assert!(
            modal_raw.contains(HERDR_TOKYO_NIGHT_DAY.accent_primary)
                && modal_raw.contains(HERDR_TOKYO_NIGHT_DAY.mint),
            "Quick Peek debe renderizar usando el tema activo"
        );
    }

    #[test]
    fn test_tools_classification_dedup_opencode_and_pi() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use hudr2::opencode::{clear_message_stats_cache, read_opencode_session};
        use hudr2::pi::{clear_pi_tail_cache, read_pi_session_file};
        use std::io::Write;

        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("opencode.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE session (
                id TEXT PRIMARY KEY,
                directory TEXT,
                title TEXT,
                model TEXT,
                cost REAL,
                tokens_input INTEGER,
                tokens_output INTEGER,
                time_created INTEGER,
                time_updated INTEGER,
                time_archived INTEGER
            );
            CREATE TABLE message (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                role TEXT,
                time_created INTEGER,
                time_updated INTEGER,
                data TEXT
            );
            CREATE TABLE part (
                id TEXT PRIMARY KEY,
                session_id TEXT,
                message_id TEXT,
                type TEXT,
                data TEXT,
                time_created INTEGER,
                time_updated INTEGER
            );",
        )
        .unwrap();

        let proj_dir = "d:/work/tools-test";
        let now = 1_720_000_000i64;
        conn.execute(
            "INSERT INTO session VALUES ('ses_tools', ?, 'Tools Session', 'gemini-3.8-flash', 0.0, 100, 20, ?, ?, NULL)",
            rusqlite::params![proj_dir, now - 100, now],
        )
        .unwrap();

        // Message row also contains mirrored tools + a non-tool {"type":"file","name":"readme.md"}
        let msg_json = r#"{
            "role": "assistant",
            "content": [
                {"type":"tool","name":"read","state":{"input":{"path":"src/main.rs"}}},
                {"type":"tool","name":"bash","state":{"input":{"command":"cargo test"}}},
                {"type":"file","name":"readme.md"}
            ]
        }"#;
        conn.execute(
            "INSERT INTO message VALUES ('m1', 'ses_tools', 'assistant', ?, ?, ?)",
            rusqlite::params![now - 50, now - 50, msg_json],
        )
        .unwrap();

        // Part rows hold the canonical 8 tool calls + 1 step-finish with "name":"done"
        let parts = [
            ("p1", "tool", r#"{"type":"tool","tool":"mem_read"}"#),
            ("p2", "tool", r#"{"type":"tool","tool":"mem_write"}"#),
            ("p3", "tool", r#"{"type":"tool","tool":"todoread"}"#),
            ("p4", "tool", r#"{"type":"tool","tool":"todowrite"}"#),
            ("p5", "tool", r#"{"type":"tool","tool":"thread_reply"}"#),
            ("p6", "tool", r#"{"type":"tool","tool":"read","state":{"input":{"path":"src/main.rs"}}}"#),
            ("p7", "tool", r#"{"type":"tool","tool":"apply_patch","state":{"input":{"filePath":"./src\\a.rs"}}}"#),
            ("p8", "tool", r#"{"type":"tool","tool":"bash"}"#),
            ("px", "tool", r#"{"type":"tool","tool":"execute","state":{"metadata":{"toolCalls":[{"tool":"engram.mem_save","status":"completed"},{"tool":"grep","status":"completed"},{"tool":"write","status":"pending"}]}}}"#),
            ("p9", "step-finish", r#"{"type":"step-finish","name":"done","tokens":{"input":100,"output":20}}"#),
        ];
        for (idx, (pid, ptype, pdata)) in parts.iter().enumerate() {
            conn.execute(
                "INSERT INTO part VALUES (?, 'ses_tools', 'm1', ?, ?, ?, ?)",
                rusqlite::params![pid, ptype, pdata, now - 40 + idx as i64, now - 40 + idx as i64],
            )
            .unwrap();
        }
        drop(conn);

        unsafe {
            std::env::set_var("OPENCODE_DB_PATH", db_path.to_str().unwrap());
        }
        clear_message_stats_cache();
        let oc = read_opencode_session(proj_dir, &[], &[], None, None);
        unsafe {
            std::env::remove_var("OPENCODE_DB_PATH");
        }
        clear_message_stats_cache();

        assert_eq!(oc.tool_total, 10, "Count completed inner calls instead of the wrapper");
        assert_eq!(oc.tool_engram, 3, "Include the recorded inner Engram call");
        assert_eq!(oc.tool_reads, 2, "Include the recorded inner grep");
        assert_eq!(oc.tool_writes, 1, "Solo 'apply_patch' cuenta como escritura (no mem_write/todowrite)");
        assert_eq!(oc.tool_bash, 1);
        assert_eq!(oc.attributed_changes.files_count, 1);

        // Pi .jsonl with expanded tool aliases + path normalization
        clear_pi_tail_cache();
        let jsonl_path = tmp.path().join("pi-tools.jsonl");
        let mut f = std::fs::File::create(&jsonl_path).unwrap();
        writeln!(
            f,
            r#"{{"type":"message","message":{{"role":"assistant","model":"gpt-5.6-sol","provider":"cpamc","usage":{{"input":200,"output":50,"totalTokens":250}},"content":[{{"type":"toolCall","name":"find"}},{{"type":"toolCall","name":"ls"}},{{"type":"toolCall","name":"apply_patch","arguments":{{"path":"./src/a.rs"}}}},{{"type":"toolCall","name":"write_file","arguments":{{"file_path":"src\\a.rs"}}}},{{"type":"toolCall","name":"edit_file","arguments":{{"filePath":"src/a.rs"}}}},{{"type":"toolCall","name":"multi_edit","arguments":{{"path":"./src/a.rs"}}}},{{"type":"toolCall","name":"run_command"}},{{"type":"toolCall","name":"exec"}},{{"type":"toolCall","name":"cmd"}},{{"type":"toolCall","name":"mem_save"}},{{"type":"toolCall","name":"mem_read"}},{{"type":"toolCall","name":"todowrite"}}]}}}}"#
        )
        .unwrap();
        f.flush().unwrap();

        let pi = read_pi_session_file(&jsonl_path, &[], "idle").unwrap();
        clear_pi_tail_cache();

        assert_eq!(pi.tool_total, 12);
        assert_eq!(pi.tool_reads, 2, "find + ls");
        assert_eq!(pi.tool_writes, 4, "apply_patch + write_file + edit_file + multi_edit");
        assert_eq!(pi.tool_bash, 3, "run_command + exec + cmd");
        assert_eq!(pi.tool_engram, 2, "mem_save + mem_read");
        assert_eq!(
            pi.attributed_changes.files_count, 1,
            "./src/a.rs y src\\a.rs deben normalizarse a un solo archivo modificado"
        );
    }

    #[test]
    fn test_herramientas_card_renders_subagents_other_theme_and_narrow_fit() {
        use hudr2::models::{AgentSession, SubagentInvocation};
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;

        let mut state = AppState::new();
        state.tabbed = true;
        state.active_tab = hudr2::state::ActiveTab::Codigo;
        state.collapsed_cards[9] = false;
        state.snapshot.agent_session = AgentSession {
            tool_total: 15,
            tool_reads: 6,
            tool_writes: 4,
            tool_bash: 2,
            tool_engram: 1,
            subagent_invocations: vec![
                SubagentInvocation {
                    session_id: "sub1".to_string(),
                    role: "explore".to_string(),
                    status: "idle".to_string(),
                    ..Default::default()
                },
                SubagentInvocation {
                    session_id: "sub2".to_string(),
                    role: "worker".to_string(),
                    status: "working".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        for w in [32usize, 36usize, 48usize] {
            let out = ui::render_screen_tabbed(
                &state.snapshot,
                &state.collapsed_cards,
                None,
                None,
                &[],
                &state.hidden_cards,
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(hudr2::state::ActiveTab::Codigo),
            );
            for line in &out.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea en Herramientas excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let raw = out.lines.join("\n");
            let clean = ui::strip_ansi(&raw);
            assert!(
                clean.contains("mem: 1"),
                "mem: 1 no debe recortarse en ancho {w}:\n{clean}"
            );
            assert!(
                clean.contains("$ 2 cmds") && clean.contains("2 otros"),
                "Debe mostrar '$ 2 cmds' y reconciliar '2 otros' en ancho {w}:\n{clean}"
            );
            assert!(
                clean.contains("subagentes: 2") || clean.contains("subag: 2"),
                "Debe renderizar subagentes en ancho {w}:\n{clean}"
            );
            if w >= 42 {
                assert!(clean.contains("6 lecturas") && clean.contains("4 escritu"));
                assert!(clean.contains("subagentes: 2"));
            } else {
                assert!(clean.contains("6 lect") && clean.contains("4 escr"));
            }
            assert!(
                raw.contains(HERDR_TOKYO_NIGHT_DAY.accent_secondary)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.cyan)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.coral)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim),
                "Tarjeta Herramientas debe usar colores del tema activo en ancho {w}"
            );
        }
    }

    #[test]
    fn test_integraciones_security_non_agy_oauth_no_google_leak_api_key_sweep_and_discovery() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            use hudr2::app::{select_accounts_for_refresh, select_yellow_zone_prewarm_candidates};
            use hudr2::models::{AccountQuota, QuotaPool};
            use hudr2::quotas::{
                UNFETCHED_RESET, discover_accounts_for, fetch_quota_for_account_with_cache,
                is_available_for, needs_refresh, parse_api_key_accounts_from_opencode_json,
            };
            use std::collections::HashSet;

            let tmp = tempfile::tempdir().unwrap();
            let auths_dir = tmp.path().join("auths");
            std::fs::create_dir_all(&auths_dir).unwrap();

            let claude_path = auths_dir.join("claude-pro-oauth.json");
            std::fs::write(
                &claude_path,
                r#"{
                    "type": "claude",
                    "access_token": "tok_claude_secret",
                    "plan_type": "pro",
                    "disabled": false,
                    "expired": "2035-01-01T00:00:00Z"
                }"#,
            )
            .unwrap();

            let kimi_path = auths_dir.join("kimi-disabled.json");
            std::fs::write(
                &kimi_path,
                r#"{
                    "type": "kimi",
                    "access_token": "tok_kimi_secret",
                    "disabled": true,
                    "expired": "2035-01-01T00:00:00Z"
                }"#,
            )
            .unwrap();

            let ws_profiles_dir = tmp.path().join("ws-profiles");
            std::fs::create_dir_all(ws_profiles_dir.join(".gentle-ai")).unwrap();
            std::fs::write(
                ws_profiles_dir.join(".gentle-ai/profiles.json"),
                r#"{"profiles":{"pi":{"orchestrator":"custompi/model-z"}}}"#,
            )
            .unwrap();

            let missing_cfg = tmp.path().join("missing-config.yaml");
            let missing_oc = tmp.path().join("missing-opencode.json");
            let hudr2_cfg = tmp.path().join("hudr2.json");
            std::fs::write(&hudr2_cfg, "{}").unwrap();

            let (discovered, pi_only_available) = {
                let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                unsafe {
                    std::env::set_var("CLIPROXY_AUTHS_DIR", auths_dir.to_str().unwrap());
                    std::env::set_var("CLIPROXY_CONFIG_PATH", missing_cfg.to_str().unwrap());
                    std::env::set_var("OPENCODE_CONFIG_PATH", missing_oc.to_str().unwrap());
                    std::env::set_var("HUDR2_CONFIG_PATH", hudr2_cfg.to_str().unwrap());
                    std::env::remove_var("GENTLE_AI_PROFILES_PATH");
                    std::env::remove_var("PI_PROFILES_PATH");
                }
                let mut accs = Vec::new();
                discover_accounts_for(tmp.path().to_str().unwrap(), &mut accs);

                // Vaciar auths_dir para probar workspace con solo .gentle-ai/profiles.json
                let empty_auths = tmp.path().join("empty-auths");
                std::fs::create_dir_all(&empty_auths).unwrap();
                unsafe {
                    std::env::set_var("CLIPROXY_AUTHS_DIR", empty_auths.to_str().unwrap());
                }
                let avail = is_available_for(ws_profiles_dir.to_str().unwrap());

                unsafe {
                    std::env::remove_var("CLIPROXY_AUTHS_DIR");
                    std::env::remove_var("CLIPROXY_CONFIG_PATH");
                    std::env::remove_var("OPENCODE_CONFIG_PATH");
                    std::env::remove_var("HUDR2_CONFIG_PATH");
                }
                (accs, avail)
            };

            // 1. OAuth no-AGY y no-Codex no deben nacer sin consultar ni ser disparadas al loop de Google
            let claude_acc = discovered
                .iter()
                .find(|a| a.prefix == "claude")
                .expect("debe descubrir cuenta OAuth claude");
            assert_eq!(claude_acc.reset_5h, "pro");
            assert_eq!(claude_acc.rem_5h, 100);
            assert!(!claude_acc.has_error);
            assert!(
                !needs_refresh(claude_acc),
                "cuenta OAuth no-AGY válida en disco no debe pedir refresh remoto"
            );

            let kimi_acc = discovered
                .iter()
                .find(|a| a.prefix == "kimi")
                .expect("debe descubrir cuenta OAuth kimi");
            assert!(kimi_acc.has_error);
            assert_eq!(kimi_acc.error_msg, "deshabilitado");

            // Incluso si una cuenta OAuth no-AGY queda con UNFETCHED_RESET, NO debe enviar su token a QUOTA_URL
            let mut claude_forced = AccountQuota {
                prefix: "claude".to_string(),
                auth_file: claude_path.to_str().unwrap().to_string(),
                rem_5h: 0,
                reset_5h: UNFETCHED_RESET.to_string(),
                rem_wk: 0,
                reset_wk: UNFETCHED_RESET.to_string(),
                is_critical: false,
                is_warning: false,
                has_error: false,
                error_msg: String::new(),
                pools: vec![QuotaPool {
                    label: "Claude Pro".to_string(),
                    percent: 0,
                    reset: UNFETCHED_RESET.to_string(),
                    pace: "sin consultar".to_string(),
                }],
            };
            let cache_path = tmp.path().join("cache.json");
            let status =
                fetch_quota_for_account_with_cache(&mut claude_forced, Some(&cache_path)).await;
            assert_eq!(
                status, 200,
                "OAuth no-AGY debe validarse localmente en disco sin pegar a Google QUOTA_URL (msg={})",
                claude_forced.error_msg
            );
            assert!(!claude_forced.has_error);
            assert_eq!(claude_forced.reset_5h, "pro");
            assert_eq!(claude_forced.rem_5h, 100);

            // 2. API keys no deben entrar en barridos force_all ni perder su rem_5h/rem_wk manual/calculado
            let mut api_acc = AccountQuota {
                prefix: "tavoclaude".to_string(),
                auth_file: "config.yaml#tavoclaude".to_string(),
                rem_5h: 12,
                reset_5h: "api-key".to_string(),
                rem_wk: 45,
                reset_wk: "api-key".to_string(),
                is_critical: false,
                is_warning: true,
                has_error: false,
                error_msg: String::new(),
                pools: Vec::new(),
            };
            let active = HashSet::from(["tavoclaude".to_string()]);
            assert!(
                select_accounts_for_refresh(&[api_acc.clone()], Some("tavoclaude"), &active, true, false)
                    .is_empty(),
                "API key nunca debe entrar a select_accounts_for_refresh incluso con force_all=true"
            );
            let api_status =
                fetch_quota_for_account_with_cache(&mut api_acc, Some(&cache_path)).await;
            assert_eq!(api_status, 200);
            assert_eq!(api_acc.rem_5h, 12);
            assert_eq!(api_acc.rem_wk, 45);

            // 3. Tres API keys saludables no deben bloquear el prewarm amarillo de cuentas AGY
            let agy1 = AccountQuota {
                prefix: "t6-agy1".to_string(),
                auth_file: auths_dir.join("antigravity-t6-agy1.json").display().to_string(),
                rem_5h: 15,
                reset_5h: "1h 20m".to_string(),
                rem_wk: 60,
                reset_wk: "3d 0h".to_string(),
                is_critical: false,
                is_warning: true,
                has_error: false,
                error_msg: String::new(),
                pools: vec![QuotaPool {
                    label: "Gemini 3 Pro".to_string(),
                    percent: 15,
                    reset: "1h 20m".to_string(),
                    pace: "ok".to_string(),
                }],
            };
            let agy2 = AccountQuota {
                prefix: "t6-agy2".to_string(),
                auth_file: auths_dir.join("antigravity-t6-agy2.json").display().to_string(),
                rem_5h: 0,
                reset_5h: UNFETCHED_RESET.to_string(),
                rem_wk: 0,
                reset_wk: UNFETCHED_RESET.to_string(),
                is_critical: false,
                is_warning: false,
                has_error: false,
                error_msg: String::new(),
                pools: Vec::new(),
            };
            let mut mixed_accounts = vec![agy1, agy2];
            for idx in 1..=3 {
                mixed_accounts.push(AccountQuota {
                    prefix: format!("apikey{idx}"),
                    auth_file: format!("config.yaml#apikey{idx}"),
                    rem_5h: 100,
                    reset_5h: "api-key".to_string(),
                    rem_wk: 100,
                    reset_wk: "api-key".to_string(),
                    is_critical: false,
                    is_warning: false,
                    has_error: false,
                    error_msg: String::new(),
                    pools: Vec::new(),
                });
            }
            let prewarm = select_yellow_zone_prewarm_candidates(
                &mixed_accounts,
                &HashSet::from(["t6-agy1".to_string()]),
                "gemini-3-pro",
                240,
                2,
            );
            assert!(
                prewarm.iter().any(|a| a.prefix == "t6-agy2"),
                "API keys saludables no deben impedir prewarm de respaldo AGY: {:?}",
                prewarm.iter().map(|a| &a.prefix).collect::<Vec<_>>()
            );

            // 4. opencode.json ignora zen/ y zenwarp/
            let oc_json = r#"{
                "provider": {
                    "custom": {
                        "models": {
                            "zen/glm-5-free": {},
                            "zenwarp/gpt-5": {},
                            "tavoclaude/claude-opus-5-5": {}
                        }
                    }
                }
            }"#;
            let parsed_oc = parse_api_key_accounts_from_opencode_json(oc_json);
            assert_eq!(parsed_oc, vec![("tavoclaude".to_string(), "Claude".to_string())]);

            // 5. Workspace con solo .gentle-ai/profiles.json debe habilitar disponibilidad
            assert!(
                pi_only_available,
                "is_available_for debe devolver true en workspace con .gentle-ai/profiles.json"
            );
        });
    }

    #[test]
    fn test_integraciones_errored_codex_agy_health_and_theme_rendering() {
        use hudr2::models::{AccountQuota, AgentSession, QuotaPool, TelemetrySnapshot};
        use hudr2::quotas::{
            UNFETCHED_RESET, apply_quota_error, evaluate_account_for_model,
            hydrate_accounts_from_cache, record_cached_quota_error_at,
        };
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;

        let tmp = tempfile::tempdir().unwrap();
        let cache_path = tmp.path().join("quota-cache.json");

        // 1. apply_quota_error en AGY 429 limpia is_critical / is_warning y evaluate_account_for_model no marca crítico
        let mut agy_acc = AccountQuota {
            prefix: "t6-agy-err".to_string(),
            auth_file: "antigravity-t6-err.json".to_string(),
            rem_5h: 3,
            reset_5h: "2h 10m".to_string(),
            rem_wk: 0,
            reset_wk: "3d 0h".to_string(),
            is_critical: true,
            is_warning: true,
            has_error: false,
            error_msg: String::new(),
            pools: vec![QuotaPool {
                label: "Gemini 3 Pro".to_string(),
                percent: 3,
                reset: "2h 10m".to_string(),
                pace: "ok".to_string(),
            }],
        };
        apply_quota_error(&mut agy_acc, 429, &serde_json::json!({}));
        assert!(agy_acc.has_error);
        assert_eq!(agy_acc.error_msg, "rate limited");
        assert!(!agy_acc.is_critical);
        assert!(!agy_acc.is_warning);
        let eff = evaluate_account_for_model(&agy_acc, "gemini-3-pro");
        assert!(!eff.is_critical && !eff.is_warning);

        // 2. Codex 403 en caché e hidratación preserva "acceso denegado"
        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let mut codex_acc = AccountQuota {
            prefix: "t6-codex-err".to_string(),
            auth_file: "t6-codex-err.json".to_string(),
            rem_5h: 0,
            reset_5h: UNFETCHED_RESET.to_string(),
            rem_wk: 0,
            reset_wk: UNFETCHED_RESET.to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![QuotaPool {
                label: "Codex Plus".to_string(),
                percent: 0,
                reset: UNFETCHED_RESET.to_string(),
                pace: "sin consultar".to_string(),
            }],
        };
        record_cached_quota_error_at(
            &mut codex_acc,
            403,
            &serde_json::Value::Null,
            now_epoch,
            Some(&cache_path),
        );
        assert!(codex_acc.has_error);
        assert_eq!(codex_acc.error_msg, "acceso denegado");

        let mut hydrated_codex = AccountQuota {
            has_error: false,
            error_msg: String::new(),
            ..codex_acc.clone()
        };
        hydrate_accounts_from_cache(
            std::slice::from_mut(&mut hydrated_codex),
            Some(&cache_path),
        );
        assert!(hydrated_codex.has_error);
        assert_eq!(hydrated_codex.error_msg, "acceso denegado");

        // 3. Tarjeta Integraciones con tema activo muestra error Codex (no [sin consultar]), sin Wk mint y sin ! 1 crític
        let snap = TelemetrySnapshot {
            agent_session: AgentSession {
                local_prefix: Some("t6-agy-err".to_string()),
                model: "gemini-3-pro".to_string(),
                model_short: "gemini-3-pro".to_string(),
                ..Default::default()
            },
            accounts: vec![agy_acc, hydrated_codex],
            ..Default::default()
        };
        let collapsed = [false; 13];
        let hidden = HashSet::new();
        let out = ui::render_screen_tabbed(
            &snap,
            &collapsed,
            None,
            None,
            &[],
            &hidden,
            56,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Modelos),
        );
        let raw = out.lines.join("\n");
        let clean = ui::strip_ansi(&raw);
        assert!(
            clean.contains("acceso den"),
            "Codex con error y UNFETCHED_RESET debe mostrar error y no [sin consultar]:\n{clean}"
        );
        assert!(
            !clean.contains("[sin consultar]"),
            "No debe ocultar error tras [sin consultar]:\n{clean}"
        );
        assert!(
            !clean.contains("1 crític"),
            "Cuenta con error no debe contarse como crític:\n{clean}"
        );
        let agy_line = out
            .lines
            .iter()
            .find(|l| ui::strip_ansi(l).contains("Wk:"))
            .expect("debe renderizar fila de AGY con Wk:");
        assert!(
            !agy_line.contains(HERDR_TOKYO_NIGHT_DAY.mint),
            "Cuenta AGY con error no debe pintar Wk en mint:\n{}",
            agy_line
        );
        let int_bounds = out
            .bounds
            .iter()
            .find(|b| b.id == "integraciones")
            .expect("debe registrar bounds de integraciones");
        let int_raw = out.lines[int_bounds.start_line..=int_bounds.end_line].join("\n");
        assert!(
            agy_line.contains(HERDR_TOKYO_NIGHT_DAY.amber)
                && int_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim)
                && int_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_primary),
            "Tarjeta Integraciones debe usar paleta del tema activo"
        );
    }

    #[test]
    fn test_orquestadores_sovereign_non_gemini_agy_active_subagents_cwd_panes_and_primary() {
        use hudr2::models::{
            AccountQuota, AgentSession, HerdrPane, OrchestratorStatus, QuotaPool, SubagentInvocation,
        };
        use hudr2::orchestrators::discover_orchestrators;
        use hudr2::quotas::evaluate_account_for_model;
        use std::collections::HashMap;

        let tmp = tempfile::tempdir().unwrap();
        let target_dir = tmp.path().join("ws-t7");
        let other_dir = tmp.path().join("ws-foreign");
        std::fs::create_dir_all(&target_dir).unwrap();
        std::fs::create_dir_all(&other_dir).unwrap();

        let profiles_path = tmp.path().join("missing-profiles.json");
        let opencode_path = tmp.path().join("opencode.json");
        let oc_json = serde_json::json!({
            "agent": {
                "main-orch": {
                    "mode": "primary",
                    "model": "agy-t7/claude-opus-4-6",
                    "permission": {
                        "task": {
                            "*": "deny",
                            "worker-a": "allow"
                        }
                    }
                },
                "review-orchestrator": {
                    "mode": "primary",
                    "model": "agy-t7/gemini-3-pro"
                },
                "worker-a": {
                    "mode": "subagent",
                    "model": "agy-t7/gemini-3-flash"
                },
                "worker-b": {
                    "mode": "subagent",
                    "model": "agy-t7/gemini-3-flash"
                },
                "sdd-explore-x": {
                    "mode": "subagent",
                    "model": "agy-t7/gemini-3-flash"
                }
            }
        });
        std::fs::write(
            &opencode_path,
            serde_json::to_string_pretty(&oc_json).unwrap(),
        )
        .unwrap();

        let acc = AccountQuota {
            prefix: "agy-t7".to_string(),
            auth_file: "antigravity-t7.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 50m".to_string(),
            rem_wk: 100,
            reset_wk: "4d 10h".to_string(),
            is_critical: false,
            is_warning: false,
            has_error: false,
            error_msg: String::new(),
            pools: vec![
                QuotaPool {
                    label: "Gemini 5h".to_string(),
                    percent: 100,
                    reset: "4h 50m".to_string(),
                    pace: "ok".to_string(),
                },
                QuotaPool {
                    label: "Gemini Wk".to_string(),
                    percent: 100,
                    reset: "4d 10h".to_string(),
                    pace: "ok".to_string(),
                },
                QuotaPool {
                    label: "Claude 5h".to_string(),
                    percent: 5,
                    reset: "2h 10m".to_string(),
                    pace: "agotado".to_string(),
                },
                QuotaPool {
                    label: "Claude Wk".to_string(),
                    percent: 10,
                    reset: "3d 0h".to_string(),
                    pace: "ok".to_string(),
                },
            ],
        };
        let accounts = vec![acc.clone()];

        // Card 3 mantiene soberanía Gemini para AGY incluso cuando Claude está agotado
        assert!(
            !evaluate_account_for_model(&acc, "claude-opus-4-6").is_critical,
            "Integraciones AGY debe seguir evaluando salud Gemini soberana"
        );

        let target_str = target_dir.to_str().unwrap();
        let other_str = other_dir.to_str().unwrap();

        let (disc_foreign, disc_multi_pane, disc_subagent_active) = {
            let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            unsafe {
                std::env::set_var("GENTLE_AI_PROFILES_PATH", profiles_path.to_str().unwrap());
                std::env::set_var("OPENCODE_CONFIG_PATH", opencode_path.to_str().unwrap());
            }

            let empty_session = AgentSession::default();
            let mut foreign_tokens = HashMap::new();
            foreign_tokens.insert("profile".to_string(), "main-orch".to_string());
            let foreign_panes = vec![HerdrPane {
                pane_id: "w2:p1".to_string(),
                cwd: Some(other_str.to_string()),
                agent_status: Some("working".to_string()),
                tokens: foreign_tokens,
                ..Default::default()
            }];
            let d1 = discover_orchestrators(target_str, &accounts, &empty_session, &foreign_panes);

            let mut same_tokens = HashMap::new();
            same_tokens.insert("profile".to_string(), "main-orch".to_string());
            let multi_panes = vec![
                HerdrPane {
                    pane_id: "w1:p1".to_string(),
                    cwd: Some(target_str.to_string()),
                    agent_status: Some("idle".to_string()),
                    tokens: same_tokens.clone(),
                    ..Default::default()
                },
                HerdrPane {
                    pane_id: "w1:p2".to_string(),
                    cwd: Some(target_str.to_string()),
                    agent_status: Some("working".to_string()),
                    tokens: same_tokens,
                    ..Default::default()
                },
            ];
            let d2 = discover_orchestrators(target_str, &accounts, &empty_session, &multi_panes);

            let sub_session = AgentSession {
                agent: "other-agent".to_string(),
                agent_status: "idle".to_string(),
                subagent_invocations: vec![SubagentInvocation {
                    session_id: "ses_sub_1".to_string(),
                    role: "worker-a".to_string(),
                    model: "agy-t7/gemini-3-flash".to_string(),
                    model_short: "gemini-3-flash".to_string(),
                    local_prefix: Some("agy-t7".to_string()),
                    status: "working".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let d3 = discover_orchestrators(target_str, &accounts, &sub_session, &[]);

            unsafe {
                std::env::remove_var("GENTLE_AI_PROFILES_PATH");
                std::env::remove_var("OPENCODE_CONFIG_PATH");
            }
            (d1, d2, d3)
        };

        // 1. Soberanía por modelo en Orquestadores + mode:"primary" + permiso.task sin sdd-*
        let review = disc_foreign
            .iter()
            .find(|o| o.name == "review-orchestrator")
            .expect("agent con mode='primary' llamado review-orchestrator NO debe ocultarse");
        assert!(!review.is_critical);

        let main_foreign = disc_foreign
            .iter()
            .find(|o| o.name == "main-orch")
            .expect("main-orch debe existir");
        assert!(
            main_foreign.is_critical && main_foreign.rem_pct == 5,
            "Orquestadores debe evaluar modelo soberano claude-opus-4-6 sobre pools Claude (is_critical={}, rem_pct={})",
            main_foreign.is_critical,
            main_foreign.rem_pct
        );
        let sub_roles: Vec<&str> = main_foreign
            .subagents
            .iter()
            .map(|s| s.role.as_str())
            .collect();
        assert_eq!(
            sub_roles,
            vec!["worker-a"],
            "main-orch no-SDD debe respetar permission.task y excluir sdd-* y denegados"
        );
        assert_eq!(
            main_foreign.status,
            OrchestratorStatus::Offline,
            "Pane working de otro workspace no debe marcar Working al orquestador local"
        );

        // 2. Pane Idle antes de Pane Working en mismo workspace no debe sombrear Working
        let main_multi = disc_multi_pane
            .iter()
            .find(|o| o.name == "main-orch")
            .unwrap();
        assert_eq!(main_multi.status, OrchestratorStatus::Working);

        // 3. SubagentInvocation activa en curso marca Working al orquestador dueño
        let main_sub = disc_subagent_active
            .iter()
            .find(|o| o.name == "main-orch")
            .unwrap();
        assert_eq!(main_sub.status, OrchestratorStatus::Working);
    }

    #[test]
    fn test_migration_provider_compatibility_unfetched_codex_exclusion_and_d_preserves_active() {
        use hudr2::cleanup::{
            accounts_compatible_for_migration, get_best_healthy_target_prefix_for_source,
            migrate_critical_sessions_for_model, release_inactive_sessions_preserving,
        };
        use hudr2::models::{AccountQuota, AgentSession, QuotaPool, TelemetrySnapshot};
        use hudr2::quotas::UNFETCHED_RESET;
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use rusqlite::Connection;
        use std::collections::HashSet;

        let agy_crit = AccountQuota {
            prefix: "agy-crit".to_string(),
            auth_file: "antigravity-crit.json".to_string(),
            rem_5h: 5,
            reset_5h: "1h 10m".to_string(),
            rem_wk: 40,
            reset_wk: "3d 0h".to_string(),
            is_critical: true,
            ..Default::default()
        };
        let claude_api = AccountQuota {
            prefix: "claude-api".to_string(),
            auth_file: "config.yaml#claude-api".to_string(),
            rem_5h: 100,
            reset_5h: "api-key".to_string(),
            rem_wk: 100,
            reset_wk: "api-key".to_string(),
            ..Default::default()
        };
        let codex_ok = AccountQuota {
            prefix: "codex-ok".to_string(),
            auth_file: "codex-ok.json".to_string(),
            rem_5h: 100,
            reset_5h: "plus".to_string(),
            rem_wk: 100,
            reset_wk: "plus".to_string(),
            pools: vec![QuotaPool {
                label: "Codex Plus".to_string(),
                percent: 100,
                reset: "plus".to_string(),
                pace: "ok".to_string(),
            }],
            ..Default::default()
        };

        assert!(!accounts_compatible_for_migration(&agy_crit, &claude_api));
        assert!(!accounts_compatible_for_migration(&agy_crit, &codex_ok));
        assert_eq!(
            get_best_healthy_target_prefix_for_source(
                &agy_crit,
                &[agy_crit.clone(), claude_api.clone(), codex_ok.clone()],
                &HashSet::new(),
                "gemini-3-pro",
            ),
            None,
            "No debe migrar AGY a API key ni Codex cuando no hay otro AGY sano"
        );

        let agy_ok = AccountQuota {
            prefix: "agy-ok".to_string(),
            auth_file: "antigravity-ok.json".to_string(),
            rem_5h: 90,
            reset_5h: "4h 00m".to_string(),
            rem_wk: 90,
            reset_wk: "4d 0h".to_string(),
            ..Default::default()
        };
        assert_eq!(
            get_best_healthy_target_prefix_for_source(
                &agy_crit,
                &[agy_crit.clone(), claude_api, codex_ok, agy_ok],
                &HashSet::new(),
                "gemini-3-pro",
            ),
            Some("agy-ok".to_string())
        );

        // Unfetched Codex no dispara migración ni banner x: migrar en footer
        let codex_unfetched = AccountQuota {
            prefix: "t7-codex-unfetched".to_string(),
            auth_file: "t7-codex-unfetched.json".to_string(),
            rem_5h: 0,
            reset_5h: UNFETCHED_RESET.to_string(),
            rem_wk: 0,
            reset_wk: UNFETCHED_RESET.to_string(),
            pools: vec![QuotaPool {
                label: "Codex Plus".to_string(),
                percent: 0,
                reset: UNFETCHED_RESET.to_string(),
                pace: "sin consultar".to_string(),
            }],
            ..Default::default()
        };
        let active_codex = HashSet::from(["t7-codex-unfetched".to_string()]);
        let (mig_count, mig_msg) = migrate_critical_sessions_for_model(
            ".",
            std::slice::from_ref(&codex_unfetched),
            &active_codex,
            "gpt-5.6-sol",
        );
        assert_eq!(mig_count, 0);
        assert!(mig_msg.contains("No hay sesiones activas"));

        let snap = TelemetrySnapshot {
            agent_session: AgentSession {
                model: "gpt-5.6-sol".to_string(),
                model_short: "gpt-5.6-sol".to_string(),
                all_active_prefixes: active_codex,
                ..Default::default()
            },
            accounts: vec![codex_unfetched],
            ..Default::default()
        };
        let footer_out = ui::render_screen_tabbed(
            &snap,
            &[false; 13],
            None,
            None,
            &[],
            &HashSet::new(),
            80,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Modelos),
        );
        let footer_clean = ui::strip_ansi(&footer_out.lines.join("\n"));
        assert!(
            !footer_clean.contains("x: migrar"),
            "Codex sin consultar no debe activar 'x: migrar' en el footer:\n{footer_clean}"
        );

        // release_inactive_sessions_preserving protege active_session_id aunque no haya panes Herdr
        let tmp = tempfile::tempdir().unwrap();
        let ws_dir = tmp.path().join("ws-rel");
        std::fs::create_dir_all(&ws_dir).unwrap();
        let ws_str = ws_dir.to_str().unwrap();
        let oc_db = tmp.path().join("opencode.db");
        {
            let conn = Connection::open(&oc_db).unwrap();
            conn.execute_batch(
                "CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    directory TEXT,
                    title TEXT,
                    time_updated INTEGER,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT,
                    time_created INTEGER,
                    data TEXT
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO session (id, directory, title, time_updated, time_archived) VALUES (?1, ?2, 'Live', 9000, NULL)",
                rusqlite::params!["ses_live", ws_str],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO session (id, directory, title, time_updated, time_archived) VALUES (?1, ?2, 'Stale', 5000, NULL)",
                rusqlite::params!["ses_stale", ws_str],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO message (id, session_id, time_created, data) VALUES ('m1', 'ses_live', 9000, '{\"agent\":\"fleet-tavo\"}')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO message (id, session_id, time_created, data) VALUES ('m2', 'ses_stale', 5000, '{\"agent\":\"fleet-tavo\"}')",
                [],
            )
            .unwrap();
        }

        let res = {
            let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            unsafe {
                std::env::set_var("OPENCODE_DB_PATH", oc_db.to_str().unwrap());
                std::env::remove_var("OPENCODE_SESSION_ID");
            }
            let r = release_inactive_sessions_preserving(
                ws_str,
                &[],
                None,
                None,
                Some("ses_live"),
            );
            unsafe {
                std::env::remove_var("OPENCODE_DB_PATH");
            }
            r
        };
        assert_eq!(res.closed_count, 1);

        let conn = Connection::open(&oc_db).unwrap();
        let live_arch: Option<i64> = conn
            .query_row(
                "SELECT time_archived FROM session WHERE id = 'ses_live'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let stale_arch: Option<i64> = conn
            .query_row(
                "SELECT time_archived FROM session WHERE id = 'ses_stale'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(live_arch.is_none(), "ses_live activa no debe archivarse");
        assert!(stale_arch.is_some(), "ses_stale inactiva sí debe archivarse");
    }

    #[test]
    fn test_orquestadores_recently_finished_expiry_timer_429_alert_and_theme() {
        use hudr2::models::{
            AccountQuota, OrchestratorProfile, OrchestratorStatus, TelemetrySnapshot,
        };
        use hudr2::sound::{AlertKind, SoundMode, reset_cooldowns_for_test, try_emit_alert};
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;
        use std::time::{Duration, Instant};

        // 1. Cooldown independiente por tipo de alerta en sound.rs
        reset_cooldowns_for_test();
        assert!(!try_emit_alert(SoundMode::Off, AlertKind::FleetCompleted));
        assert!(try_emit_alert(SoundMode::Bell, AlertKind::FleetCompleted));
        assert!(
            !try_emit_alert(SoundMode::Bell, AlertKind::FleetCompleted),
            "Mismo tipo debe respetar cooldown de 1500ms"
        );
        assert!(
            try_emit_alert(SoundMode::Bell, AlertKind::QuotaCritical),
            "QuotaCritical no debe quedar bloqueado por un FleetCompleted reciente"
        );

        // 2. Cuenta con 429 rate limited marca presión alertable + expiración de recently_finished
        let mut st = AppState::new();
        st.sound_mode = SoundMode::Off;
        st.snapshot.accounts = vec![AccountQuota {
            prefix: "agy-t7-429".to_string(),
            auth_file: "antigravity-t7-429.json".to_string(),
            has_error: true,
            error_msg: "rate limited".to_string(),
            ..Default::default()
        }];
        st.snapshot.orchestrators = vec![OrchestratorProfile {
            name: "sdd-orchestrator-very-long-name".to_string(),
            display_name: "sdd-agy".to_string(),
            model: "agy-t7-429/gemini-3-pro".to_string(),
            model_short: "gemini-3-pro".to_string(),
            prefix: Some("agy-t7-429".to_string()),
            status: OrchestratorStatus::Working,
            is_critical: false,
            rem_pct: 0,
            ..Default::default()
        }];
        st.update_orchestrator_alerts();
        assert!(
            st.orch_trackers["sdd-orchestrator-very-long-name"].was_critical,
            "Error 429 rate limited en cuenta del orquestador debe registrarse como presión crítica"
        );

        st.snapshot.orchestrators[0].status = OrchestratorStatus::Idle;
        st.update_orchestrator_alerts();
        assert!(st.snapshot.orchestrators[0].recently_finished);
        assert!(st.next_orchestrator_expiry_wait().is_some());

        st.orch_trackers
            .get_mut("sdd-orchestrator-very-long-name")
            .unwrap()
            .finished_at = Some(Instant::now() - Duration::from_secs(5));
        assert!(st.expire_orchestrator_finished_flags());
        assert!(!st.snapshot.orchestrators[0].recently_finished);
        assert!(st.next_orchestrator_expiry_wait().is_none());

        // 3. Un único orquestador Idle en primer plano no debe mostrar '>> Sesiones en espera'
        let lone_idle_snap = TelemetrySnapshot {
            orchestrators: vec![OrchestratorProfile {
                name: "solo".to_string(),
                display_name: "solo".to_string(),
                model_short: "gemini-3-pro".to_string(),
                status: OrchestratorStatus::Idle,
                ..Default::default()
            }],
            ..Default::default()
        };
        let lone_out = ui::render_screen_tabbed(
            &lone_idle_snap,
            &[false; 13],
            None,
            None,
            &[],
            &HashSet::new(),
            56,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Modelos),
        );
        let lone_clean = ui::strip_ansi(&lone_out.lines.join("\n"));
        assert!(
            !lone_clean.contains("Sesiones en espera") && !lone_clean.contains("d: liberar"),
            "No debe sugerir liberar si solo hay 1 orquestador Idle sin sesiones secundarias:\n{lone_clean}"
        );

        // 4. Ancho estrecho (36 cols) preserva [x: migrar] sin recorte y Card 4 usa paleta del tema activo
        let mig_snap = TelemetrySnapshot {
            orchestrators: vec![
                OrchestratorProfile {
                    name: "sdd-orchestrator-very-long-name".to_string(),
                    display_name: "sdd-agy".to_string(),
                    model_short: "gemini-3-pro".to_string(),
                    status: OrchestratorStatus::Working,
                    is_critical: true,
                    rem_pct: 5,
                    ..Default::default()
                },
                OrchestratorProfile {
                    name: "fleet-codex".to_string(),
                    display_name: "tavocodex".to_string(),
                    model_short: "gpt-5.6-sol".to_string(),
                    status: OrchestratorStatus::Idle,
                    is_warning: true,
                    rem_pct: 20,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        for w in [36usize, 56usize] {
            let out = ui::render_screen_tabbed(
                &mig_snap,
                &[false; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Modelos),
            );
            let ob = out
                .bounds
                .iter()
                .find(|b| b.id == "orquestadores")
                .expect("debe registrar bounds de orquestadores");
            for line in &out.lines[ob.start_line..=ob.end_line] {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea en Orquestadores excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let card_raw = out.lines[ob.start_line..=ob.end_line].join("\n");
            let card_clean = ui::strip_ansi(&card_raw);
            if w == 36 {
                assert!(
                    card_clean.contains("[x: migrar]"),
                    "En ancho 36 [x: migrar] no debe truncarse:\n{card_clean}"
                );
            }
            assert!(
                card_raw.contains(HERDR_TOKYO_NIGHT_DAY.coral)
                    && card_raw.contains(HERDR_TOKYO_NIGHT_DAY.amber)
                    && card_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim)
                    && card_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_primary),
                "Tarjeta Orquestadores debe usar paleta del tema activo en ancho {w}"
            );
        }
    }

    #[test]
    fn test_cuota_de_modelos_compact_labels_agy_family_pools_and_rev4r_heterogeneous() {
        use hudr2::models::{
            AccountQuota, AgentSession, OrchestratorProfile, OrchestratorStatus, QuotaPool,
            SubAgentProfile,
        };
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;

        // 1. Honestidad de compact_model_label (sin fabricar "5-5", "3.8-flash" ni "5.6-sol")
        assert_eq!(ui::compact_model_label("claude-opus-4-6"), "opus-4-6");
        assert_eq!(
            ui::compact_model_label("claude-sonnet-4-6-20251022"),
            "sonnet-4-6"
        );
        assert_eq!(ui::compact_model_label("claude-3-7-sonnet"), "3-7-sonnet");
        assert_eq!(ui::compact_model_label("gemini-2.5-flash"), "2.5-flash");
        assert_eq!(
            ui::compact_model_label("glm-5.3-flash-free"),
            "glm-5.3-flash-free"
        );
        assert_eq!(
            ui::compact_model_label("my-solution-v1"),
            "my-solution-v1"
        );
        // Preservar nombres legados de flota existentes
        assert_eq!(ui::compact_model_label("claude-opus-5-5"), "opus-5-5");
        assert_eq!(ui::compact_model_label("claude-sonnet-5-5"), "sonnet-5-5");
        assert_eq!(ui::compact_model_label("gpt-5.6-sol"), "5.6-sol");
        assert_eq!(
            ui::compact_model_label("agy2/gemini-3.8-flash-high"),
            "3.8-flash"
        );
        assert_eq!(ui::compact_model_label("codex-auto-review"), "codex-review");

        // 2. Pools multi-familia en AGY: orch usa Gemini (100%), worker usa Claude (5% [AGOTADO])
        let agy_acc = AccountQuota {
            prefix: "agy-t8".to_string(),
            auth_file: "antigravity-t8.json".to_string(),
            rem_5h: 100,
            reset_5h: "4h 50m".to_string(),
            rem_wk: 100,
            reset_wk: "4d 10h".to_string(),
            pools: vec![
                QuotaPool {
                    label: "Gemini 5h".to_string(),
                    percent: 100,
                    reset: "4h 50m".to_string(),
                    pace: "ok".to_string(),
                },
                QuotaPool {
                    label: "Gemini Wk".to_string(),
                    percent: 100,
                    reset: "4d 10h".to_string(),
                    pace: "ok".to_string(),
                },
                QuotaPool {
                    label: "Claude 5h".to_string(),
                    percent: 5,
                    reset: "1h 20m".to_string(),
                    pace: "agotado".to_string(),
                },
                QuotaPool {
                    label: "Claude Wk".to_string(),
                    percent: 12,
                    reset: "2d 0h".to_string(),
                    pace: "bajo".to_string(),
                },
            ],
            ..Default::default()
        };
        let agy_b = AccountQuota {
            prefix: "agy-t8-b".to_string(),
            auth_file: "antigravity-t8-b.json".to_string(),
            rem_5h: 82,
            reset_5h: "3h 40m".to_string(),
            rem_wk: 90,
            reset_wk: "4d 0h".to_string(),
            ..Default::default()
        };

        let orch = OrchestratorProfile {
            name: "agy-fleet".to_string(),
            display_name: "agy-fleet".to_string(),
            model: "agy-t8/gemini-3-pro-high".to_string(),
            model_short: "gemini-3-pro".to_string(),
            prefix: Some("agy-t8".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![
                SubAgentProfile {
                    role: "worker".to_string(),
                    model: "agy-t8/claude-opus-4-6".to_string(),
                    model_short: "claude-opus-4-6".to_string(),
                    prefix: Some("agy-t8".to_string()),
                    thinking: None,
                },
                SubAgentProfile {
                    role: "review-risk".to_string(),
                    model: "agy-t8/claude-opus-4-6".to_string(),
                    model_short: "claude-opus-4-6".to_string(),
                    prefix: Some("agy-t8".to_string()),
                    thinking: None,
                },
                SubAgentProfile {
                    role: "review-readability".to_string(),
                    model: "agy-t8-b/gemini-2.5-flash".to_string(),
                    model_short: "gemini-2.5-flash".to_string(),
                    prefix: Some("agy-t8-b".to_string()),
                    thinking: None,
                },
            ],
            ..Default::default()
        };

        let mut st = AppState::new();
        st.snapshot.accounts = vec![agy_acc, agy_b];
        st.snapshot.orchestrators = vec![orch];
        st.snapshot.agent_session = AgentSession {
            agent: "agy-fleet".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("agy-t8".to_string()),
            model_short: "gemini-3-pro".to_string(),
            ..Default::default()
        };

        let out = ui::render_screen_tabbed(
            &st.snapshot,
            &[false; 13],
            None,
            None,
            &[],
            &HashSet::new(),
            72,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Modelos),
        );
        let pb = out
            .bounds
            .iter()
            .find(|b| b.id == "pools")
            .expect("debe registrar bounds de pools");
        let pools_clean = ui::strip_ansi(&out.lines[pb.start_line..=pb.end_line].join("\n"));

        let worker_line = pools_clean
            .lines()
            .find(|l| l.contains("worker"))
            .expect("debe renderizar fila worker");
        assert!(
            worker_line.contains("5%") && worker_line.contains("[AGOTADO]"),
            "worker en AGY con claude-opus-4-6 debe reflejar pool Claude 5% [AGOTADO]: {worker_line}"
        );
        assert!(
            worker_line.contains("opus-4-6"),
            "worker debe mostrar etiqueta real opus-4-6: {worker_line}"
        );

        // 3. Revisores heterogéneos no deben colapsar en rev-4r ocultando cuentas/modelos distintos
        assert!(
            !pools_clean.contains("rev-4r"),
            "reviewers con distinta cuenta/modelo no deben colapsarse en rev-4r:\n{pools_clean}"
        );
        assert!(
            pools_clean.contains("rev-risk") && pools_clean.contains("rev-read"),
            "debe mostrar filas separadas para review-risk y review-readability:\n{pools_clean}"
        );
        assert!(
            pools_clean.contains("2.5-flash") && pools_clean.contains("82%"),
            "debe preservar modelo 2.5-flash y cuota 82% de agy-t8-b:\n{pools_clean}"
        );
    }

    #[test]
    fn test_cuota_de_modelos_shared_prefix_unused_subagents_clocks_b_safety_and_theme() {
        use chrono::TimeZone;
        use hudr2::models::{
            AccountQuota, AgentSession, HerdrPane, OrchestratorProfile, OrchestratorStatus,
            QuotaPool, SubAgentProfile, SubagentInvocation, TelemetrySnapshot,
        };
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;

        let shared_acc = AccountQuota {
            prefix: "agy-shared".to_string(),
            auth_file: "antigravity-shared.json".to_string(),
            rem_5h: 92,
            reset_5h: "4h 10m".to_string(),
            rem_wk: 88,
            reset_wk: "4d 0h".to_string(),
            ..Default::default()
        };
        let warn_acc = AccountQuota {
            prefix: "agy-warn".to_string(),
            auth_file: "antigravity-warn.json".to_string(),
            rem_5h: 22,
            reset_5h: "1h 10m".to_string(),
            rem_wk: 40,
            reset_wk: "2d 0h".to_string(),
            is_warning: true,
            ..Default::default()
        };
        let crit_acc = AccountQuota {
            prefix: "agy-crit".to_string(),
            auth_file: "antigravity-crit.json".to_string(),
            rem_5h: 8,
            reset_5h: "0h 30m".to_string(),
            rem_wk: 15,
            reset_wk: "1d 0h".to_string(),
            is_critical: true,
            ..Default::default()
        };
        let api_acc = AccountQuota {
            prefix: "tavoclaude".to_string(),
            auth_file: "config.yaml#tavoclaude".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            rem_5h: 100,
            rem_wk: 100,
            ..Default::default()
        };

        let real_epoch_sec = 1_764_000_000i64;
        let expected_local_clock = chrono::Utc
            .timestamp_opt(real_epoch_sec, 0)
            .single()
            .unwrap()
            .with_timezone(&chrono::Local)
            .format("%H:%M:%S")
            .to_string();

        let mut st = AppState::new();
        st.tabbed = true;
        st.active_tab = ActiveTab::Sesion;
        st.snapshot.project_dir = "D:/my-project".to_string();
        st.snapshot.accounts = vec![shared_acc, warn_acc, crit_acc, api_acc];
        st.snapshot.orchestrators = vec![OrchestratorProfile {
            name: "fleet-shared".to_string(),
            display_name: "fleet-shared".to_string(),
            model: "agy-shared/gemini-3-pro".to_string(),
            model_short: "gemini-3-pro".to_string(),
            prefix: Some("agy-shared".to_string()),
            status: OrchestratorStatus::Working,
            subagents: vec![
                SubAgentProfile {
                    role: "worker".to_string(),
                    model: "agy-shared/gemini-3-flash".to_string(),
                    model_short: "gemini-3-flash".to_string(),
                    prefix: Some("agy-shared".to_string()),
                    thinking: None,
                },
                SubAgentProfile {
                    role: "explore".to_string(),
                    model: "agy-warn/gemini-3-flash".to_string(),
                    model_short: "gemini-3-flash".to_string(),
                    prefix: Some("agy-warn".to_string()),
                    thinking: None,
                },
                SubAgentProfile {
                    role: "verify".to_string(),
                    model: "agy-crit/gemini-3-pro".to_string(),
                    model_short: "gemini-3-pro".to_string(),
                    prefix: Some("agy-crit".to_string()),
                    thinking: None,
                },
                SubAgentProfile {
                    role: "audit".to_string(),
                    model: "agy-shared/gemini-3-flash".to_string(),
                    model_short: "gemini-3-flash".to_string(),
                    prefix: Some("agy-shared".to_string()),
                    thinking: None,
                },
            ],
            ..Default::default()
        }];

        // all_active_prefixes contiene agy-shared (del orquestador) + pane working ajeno con "worker"
        let mut active_prefixes = HashSet::new();
        active_prefixes.insert("agy-shared".to_string());
        st.snapshot.agent_session = AgentSession {
            agent: "fleet-shared".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("agy-shared".to_string()),
            model_short: "gemini-3-pro".to_string(),
            all_active_prefixes: active_prefixes,
            subagent_invocations: vec![SubagentInvocation {
                session_id: "ses_audit".to_string(),
                role: "audit".to_string(),
                model: "agy-shared/gemini-3-flash".to_string(),
                model_short: "gemini-3-flash".to_string(),
                local_prefix: Some("agy-shared".to_string()),
                status: "idle".to_string(),
                tokens_input: 100,
                tokens_output: 50,
                started_at: Some(real_epoch_sec),
                finished_at: Some(real_epoch_sec + 30),
                ..Default::default()
            }],
            ..Default::default()
        };
        st.snapshot.panes = vec![HerdrPane {
            pane_id: "w9:p1".to_string(),
            cwd: Some("D:/other-project".to_string()),
            agent: Some("worker".to_string()),
            agent_status: Some("working".to_string()),
            ..Default::default()
        }];

        // 1. Seguridad tecla 'b': bloqueada fuera de Tab Modelos o si 'saldos' está oculta;
        //    cuando activa usa fallback API key y expande Card 6
        assert!(!st.can_edit_balance_in_current_view());
        st.active_tab = ActiveTab::Modelos;
        assert!(st.can_edit_balance_in_current_view());
        st.hidden_cards.insert("saldos".to_string());
        assert!(!st.can_edit_balance_in_current_view());
        st.hidden_cards.remove("saldos");

        assert_eq!(
            st.resolve_balance_edit_target(),
            Some("tavoclaude".to_string())
        );
        st.collapsed_cards[6] = true;
        st.start_edit_balance("tavoclaude");
        assert!(
            !st.collapsed_cards[6],
            "start_edit_balance debe expandir Card 6 Saldos API para mostrar el input"
        );
        st.cancel_edit_balance();

        for w in [36usize, 56usize] {
            let out = ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Modelos),
            );
            let pb = out
                .bounds
                .iter()
                .find(|b| b.id == "pools")
                .expect("debe registrar bounds de pools");
            for line in &out.lines[pb.start_line..=pb.end_line] {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea en Cuota de Modelos excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let pools_raw = out.lines[pb.start_line..=pb.end_line].join("\n");
            let pools_clean = ui::strip_ansi(&pools_raw);
            assert!(
                pools_clean.contains("> orch"),
                "Orquestador debe estar '> orch':\n{pools_clean}"
            );
            assert!(
                pools_clean.contains("○ worker") && pools_clean.contains("○ explore"),
                "Subagentes sin invocación (incluido prefijo compartido y pane cwd ajeno) deben permanecer en '○':\n{pools_clean}"
            );
            assert!(
                pools_clean.contains("● audit") && pools_clean.contains(&expected_local_clock),
                "Subagente audit finalizado debe mostrar '●' y hora local {expected_local_clock}:\n{pools_clean}"
            );
            assert!(
                pools_raw.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                    && pools_raw.contains(HERDR_TOKYO_NIGHT_DAY.amber)
                    && pools_raw.contains(HERDR_TOKYO_NIGHT_DAY.coral)
                    && pools_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_primary)
                    && pools_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_muted)
                    && pools_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim),
                "Tarjeta Cuota de Modelos (fleet) debe usar paleta del tema activo en ancho {w}"
            );
        }

        // 2. Fallback legado con etiqueta larga sin exceder ancho ni usar colores oscuros fijos
        let legacy_snap = TelemetrySnapshot {
            accounts: vec![AccountQuota {
                prefix: "agy-legacy".to_string(),
                auth_file: "antigravity-legacy.json".to_string(),
                pools: vec![
                    QuotaPool {
                        label: "Gemini 3.8 Flash (Extended)".to_string(),
                        percent: 90,
                        reset: "4h 50m".to_string(),
                        pace: "ok".to_string(),
                    },
                    QuotaPool {
                        label: "Warn Pool".to_string(),
                        percent: 35,
                        reset: "2h 00m".to_string(),
                        pace: "bajo".to_string(),
                    },
                    QuotaPool {
                        label: "Crit Pool".to_string(),
                        percent: 10,
                        reset: "0h 40m".to_string(),
                        pace: "agotado".to_string(),
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let leg_out = ui::render_screen_tabbed(
            &legacy_snap,
            &[false; 13],
            None,
            None,
            &[],
            &HashSet::new(),
            36,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Modelos),
        );
        let lpb = leg_out
            .bounds
            .iter()
            .find(|b| b.id == "pools")
            .expect("debe registrar bounds legacy de pools");
        for line in &leg_out.lines[lpb.start_line..=lpb.end_line] {
            assert!(
                ui::string_width(line) <= 36,
                "Fallback legacy excede ancho 36: {}",
                ui::strip_ansi(line)
            );
        }
        let leg_raw = leg_out.lines[lpb.start_line..=lpb.end_line].join("\n");
        assert!(
            leg_raw.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                && leg_raw.contains(HERDR_TOKYO_NIGHT_DAY.amber)
                && leg_raw.contains(HERDR_TOKYO_NIGHT_DAY.coral)
                && leg_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_primary)
                && leg_raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim),
            "Fallback legacy de Cuota de Modelos debe usar paleta del tema activo"
        );
    }

    #[test]
    fn test_saldos_api_cross_session_pi_baseline_case_insensitive_and_config_isolation() {
        use hudr2::quotas::{
            calculate_api_key_balance_at, get_user_configured_budget_at,
        };
        use hudr2::state::save_account_budget;

        let tmp = tempfile::tempdir().unwrap();
        let cfg_a = tmp.path().join("cfg-a.json");
        let cfg_b = tmp.path().join("cfg-b.json");
        std::fs::write(&cfg_b, "{}").unwrap();

        // 1. Claves case-insensitive y aislamiento por --config / AppState::with_config (sin HUDR2_CONFIG_PATH)
        save_account_budget(&cfg_a, "TavoClaude", Some(25.0), 0.0, None).unwrap();
        assert_eq!(
            get_user_configured_budget_at("tavoclaude", Some(&cfg_a)),
            Some(25.0)
        );
        assert_eq!(
            get_user_configured_budget_at("tavoclaude", Some(&cfg_b)),
            None
        );

        save_account_budget(&cfg_a, "tavoclaude", Some(30.0), 1.0, None).unwrap();
        let raw_a = std::fs::read_to_string(&cfg_a).unwrap();
        let parsed_a: serde_json::Value = serde_json::from_str(&raw_a).unwrap();
        let budgets_a = parsed_a["account_budgets"].as_object().unwrap();
        assert_eq!(
            budgets_a.len(),
            1,
            "save_account_budget no debe duplicar claves con distinto case: {budgets_a:?}"
        );

        let mut st = AppState::with_config(Some(cfg_a.clone()), None);
        st.start_edit_balance("tavoclaude");
        assert_eq!(
            st.balance_input_buffer, "30.00",
            "start_edit_balance debe leer desde st.config_path y no desde archivo global"
        );
        st.update_balance_input_buffer("42.50".to_string());
        st.commit_balance();
        assert_eq!(
            get_user_configured_budget_at("tavoclaude", Some(&cfg_a)),
            Some(42.50)
        );
        assert_eq!(
            get_user_configured_budget_at("tavoclaude", Some(&cfg_b)),
            None
        );

        // 2. Contabilidad cross-session cuando se pasa a Pi (session_id: None) desde OpenCode
        save_account_budget(
            &cfg_a,
            "tavoclaude",
            Some(20.0),
            4.10,
            Some("ses_oc_1".to_string()),
        )
        .unwrap();
        let (_, rem_to_pi, _, cost_to_pi) =
            calculate_api_key_balance_at("tavoclaude", 1.50, None, Some(&cfg_a));
        assert!((cost_to_pi - 1.50).abs() < 1e-6);
        assert!((rem_to_pi.unwrap() - 18.50).abs() < 1e-6);

        // 3. Línea base guardada en Pi (session_id: None)
        save_account_budget(&cfg_a, "tavoclaude", Some(20.0), 4.10, None).unwrap();
        // Misma sesión Pi (costo siguió subiendo >= baseline)
        let (_, rem_same_pi, _, cost_same_pi) =
            calculate_api_key_balance_at("tavoclaude", 4.60, None, Some(&cfg_a));
        assert!((cost_same_pi - 0.50).abs() < 1e-6);
        assert!((rem_same_pi.unwrap() - 19.50).abs() < 1e-6);

        // Nueva sesión Pi (costo reinició por debajo de baseline)
        let (_, rem_fresh_pi, _, cost_fresh_pi) =
            calculate_api_key_balance_at("tavoclaude", 0.75, None, Some(&cfg_a));
        assert!((cost_fresh_pi - 0.75).abs() < 1e-6);
        assert!((rem_fresh_pi.unwrap() - 19.25).abs() < 1e-6);

        // Cambio hacia sesión OpenCode
        let (_, rem_pi_to_oc, _, cost_pi_to_oc) =
            calculate_api_key_balance_at("tavoclaude", 0.75, Some("ses_oc_2"), Some(&cfg_a));
        assert!((cost_pi_to_oc - 0.75).abs() < 1e-6);
        assert!((rem_pi_to_oc.unwrap() - 19.25).abs() < 1e-6);
    }

    #[test]
    fn test_saldos_api_root_plus_child_cost_cwd_panes_billing_provider_and_theme() {
        use hudr2::models::{AccountQuota, AgentSession, HerdrPane, QuotaPool, SubagentInvocation};
        use hudr2::quotas::{
            account_billing_info, api_account_attributed_usage_in_dir,
            is_api_account_active_in_dir,
        };
        use hudr2::state::{ActiveTab, save_account_budget};
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::{HashMap, HashSet};

        // 1. Suma combinada de root + subagentes + exclusión de panes de otro cwd
        let work_acc = AccountQuota {
            prefix: "work-key".to_string(),
            auth_file: "config.yaml#work-key".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            rem_5h: 100,
            rem_wk: 100,
            pools: vec![QuotaPool {
                label: "DeepSeek API".to_string(),
                percent: 100,
                reset: "api-key".to_string(),
                pace: "$0.000".to_string(),
            }],
            ..Default::default()
        };
        let gpt_custom_acc = AccountQuota {
            prefix: "corp-ai".to_string(),
            auth_file: "config.yaml#corp-ai".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            pools: vec![QuotaPool {
                label: "GPT API".to_string(),
                percent: 100,
                reset: "api-key".to_string(),
                pace: "$0.000".to_string(),
            }],
            ..Default::default()
        };
        let crit_acc = AccountQuota {
            prefix: "crit-key".to_string(),
            auth_file: "config.yaml#crit-key".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            rem_5h: 5,
            rem_wk: 5,
            is_critical: true,
            ..Default::default()
        };
        let unset_acc = AccountQuota {
            prefix: "unset-key".to_string(),
            auth_file: "config.yaml#unset-key".to_string(),
            reset_5h: "api-key".to_string(),
            reset_wk: "api-key".to_string(),
            ..Default::default()
        };

        let mut foreign_tokens = HashMap::new();
        foreign_tokens.insert("prefix".to_string(), "crit-key".to_string());
        foreign_tokens.insert("cost".to_string(), "9.00".to_string());
        foreign_tokens.insert("turn_count".to_string(), "20".to_string());
        let foreign_pane = HerdrPane {
            pane_id: "w2:p9".to_string(),
            cwd: Some("D:/ws-other".to_string()),
            agent_status: Some("working".to_string()),
            tokens: foreign_tokens,
            ..Default::default()
        };

        let session = AgentSession {
            session_id: Some("ses_root".to_string()),
            agent: "main".to_string(),
            agent_status: "working".to_string(),
            local_prefix: Some("work-key".to_string()),
            model: "work-key/deepseek-v3".to_string(),
            cost: 1.00,
            turn_count: 4,
            subagent_invocations: vec![SubagentInvocation {
                session_id: "ses_child".to_string(),
                role: "worker".to_string(),
                model: "work-key/deepseek-v3".to_string(),
                local_prefix: Some("work-key".to_string()),
                status: "idle".to_string(),
                cost: 0.42,
                ..Default::default()
            }],
            ..Default::default()
        };

        let panes = vec![foreign_pane];
        let (comb_cost, comb_turns) =
            api_account_attributed_usage_in_dir(&work_acc, &session, &panes, "D:/ws-a");
        assert!(
            (comb_cost - 1.42).abs() < 1e-6 && comb_turns == 5,
            "Debe sumar root ($1.00, 4t) + hijo ($0.42, 1t); obtuvo (${comb_cost}, {comb_turns})"
        );
        assert!(
            !is_api_account_active_in_dir(&crit_acc, &session, &[], &panes, "D:/ws-a"),
            "Pane working de otro cwd no debe marcar activa cuenta API del workspace actual"
        );
        let (foreign_cost, foreign_turns) =
            api_account_attributed_usage_in_dir(&crit_acc, &session, &panes, "D:/ws-a");
        assert!((foreign_cost - 0.0).abs() < 1e-6 && foreign_turns == 0);

        // 2. Detección de proveedor para billing URL desde pool cuando el prefijo es personalizado
        assert_eq!(
            account_billing_info(&work_acc),
            ("DeepSeek Platform", "https://platform.deepseek.com/top_up")
        );
        assert_eq!(
            account_billing_info(&gpt_custom_acc),
            (
                "OpenAI Platform",
                "https://platform.openai.com/settings/organization/billing/overview"
            )
        );

        // 3. Card 6 Saldos API respeta config_path, ancho <= w y paleta activa en modo normal y edición
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("saldos-ui.json");
        save_account_budget(
            &cfg,
            "work-key",
            Some(20.0),
            0.0,
            Some("ses_root".to_string()),
        )
        .unwrap();
        save_account_budget(&cfg, "crit-key", Some(10.0), 0.0, None).unwrap();

        let mut st = AppState::with_config(Some(cfg), Some("D:/ws-a".to_string()));
        for (p, reference, spent) in [("work-key", 20., 1.42), ("crit-key", 10., 9.6)] {
            st.snapshot.balances.insert(
                p.into(),
                hudr2::quotas::balances::Balance::Estimate {
                    reference,
                    spent,
                    turns: 2,
                },
            );
        }
        st.snapshot.agent_session = session;
        st.snapshot.panes = panes;
        st.snapshot.accounts = vec![work_acc, crit_acc, unset_acc];

        // Simular gasto crítico en crit-key mediante subagent_invocation ya terminado en root
        st.snapshot.agent_session.subagent_invocations.push(SubagentInvocation {
            session_id: "ses_crit".to_string(),
            role: "fix".to_string(),
            model: "crit-key/claude".to_string(),
            local_prefix: Some("crit-key".to_string()),
            status: "idle".to_string(),
            cost: 9.60,
            ..Default::default()
        });

        for editing in [false, true] {
            if editing {
                st.start_edit_balance("work-key");
            }
            for w in [36usize, 56usize] {
                let out = ui::render_screen_tabbed(
                    &st.snapshot,
                    &[false; 13],
                    None,
                    None,
                    &[],
                    &HashSet::new(),
                    w,
                    &HERDR_TOKYO_NIGHT_DAY,
                    Some(ActiveTab::Modelos),
                );
                let sb = out
                    .bounds
                    .iter()
                    .find(|b| b.id == "saldos")
                    .expect("debe registrar bounds de saldos");
                for line in &out.lines[sb.start_line..=sb.end_line] {
                    assert!(
                        ui::string_width(line) <= w,
                        "Línea en Saldos API (editing={editing}) excede ancho {w}: {}",
                        ui::strip_ansi(line)
                    );
                }
                let raw = out.lines[sb.start_line..=sb.end_line].join("\n");
                let clean = ui::strip_ansi(&raw);
                assert!(
                    clean.contains("DeepSeek Platform"),
                    "Debe mostrar consola DeepSeek por pool:\n{clean}"
                );
                if editing && w == 36 {
                    assert!(
                        clean.contains("[Enter|Esc]"),
                        "En edición ancho 36 [Enter|Esc] debe seguir visible:\n{clean}"
                    );
                }
                if !editing {
                    assert!(
                        raw.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                            && raw.contains(HERDR_TOKYO_NIGHT_DAY.coral)
                            && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_primary)
                            && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_muted)
                            && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim),
                        "Card 6 Saldos API debe usar paleta del tema activo en ancho {w}"
                    );
                } else {
                    assert!(
                        raw.contains(HERDR_TOKYO_NIGHT_DAY.amber),
                        "Modo edición Saldos API debe usar amber del tema activo"
                    );
                }
            }
            if editing {
                st.cancel_edit_balance();
            }
        }
        assert!(
            ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                56,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Modelos),
            )
            .bounds
            .iter()
            .any(|b| b.action_type == Some("open_billing_url")
                && b.action_path.as_deref() == Some("https://platform.deepseek.com/top_up"))
        );
    }

    #[test]
    fn test_engram_project_resolution_git_remote_dot_cwd_unix_epoch_and_missing_db_daemon_probe() {
        use hudr2::engram::{
            clear_engram_cache, read_engram_telemetry, resolve_engram_project_candidates,
        };
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_engram_cache();

        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("engram.db");
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let handoff_epoch = now_secs - 120;

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE observations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project TEXT,
                type TEXT,
                content TEXT,
                created_at TEXT,
                deleted_at TEXT
            );
            CREATE TABLE sync_enrolled_projects (
                project TEXT PRIMARY KEY
            );
            INSERT INTO observations (project, type, content, created_at, deleted_at)
            VALUES ('cfg-proj', 'discovery', 'config priority ok', '{now_secs}', NULL);
            INSERT INTO observations (project, type, content, created_at, deleted_at)
            VALUES ('Totopo27/hudr2', 'session_summary', '## Goal\nImplementar T10 real\n- Paso 1', '{handoff_epoch}', NULL);
            INSERT INTO sync_enrolled_projects (project) VALUES ('Totopo27/hudr2');
            INSERT INTO observations (project, type, content, created_at, deleted_at)
            VALUES ('MyMixedCase', 'decision', 'mixed case match', '{now_secs}', NULL);"
        ))
        .unwrap();
        drop(conn);

        // Case A1: .engram/config.json wins over folder basename
        let cfg_proj_dir = tmp.path().join("custom-folder");
        std::fs::create_dir_all(cfg_proj_dir.join(".engram")).unwrap();
        std::fs::write(
            cfg_proj_dir.join(".engram").join("config.json"),
            r#"{"project":"cfg-proj"}"#,
        )
        .unwrap();

        // Case A2: Git worktree/repo remote slug matches DB even when folder basename differs
        let wt_dir = tmp.path().join("hudr2-wt");
        std::fs::create_dir_all(wt_dir.join(".git")).unwrap();
        std::fs::write(
            wt_dir.join(".git").join("config"),
            "[remote \"origin\"]\n\turl = https://github.com/Totopo27/hudr2.git\n",
        )
        .unwrap();

        // Case A3: Case-insensitive fallback match on basename
        let mixed_dir = tmp.path().join("mymixedcase");
        std::fs::create_dir_all(&mixed_dir).unwrap();

        unsafe {
            std::env::set_var("ENGRAM_DB_PATH", db_path.to_str().unwrap());
            std::env::remove_var("ENGRAM_PORT");
        }

        // "." resolves real cwd name, never literal "proyecto"
        let dot_candidates = resolve_engram_project_candidates(".");
        assert!(!dot_candidates.is_empty());
        assert!(
            !dot_candidates.iter().any(|c| c == "proyecto" || c == "." || c == ".."),
            "'.' debe resolver candidatos reales: {dot_candidates:?}"
        );

        let wt_candidates = resolve_engram_project_candidates(wt_dir.to_str().unwrap());
        assert!(
            wt_candidates.contains(&"Totopo27/hudr2".to_string())
                && wt_candidates.contains(&"hudr2".to_string()),
            "Debe extraer slug y nombre del remoto git: {wt_candidates:?}"
        );

        let tele_cfg = read_engram_telemetry(cfg_proj_dir.to_str().unwrap());
        assert!(tele_cfg.online);
        assert_eq!(tele_cfg.project, "cfg-proj");
        assert_eq!(tele_cfg.obs_count, 1);

        let tele_wt = read_engram_telemetry(wt_dir.to_str().unwrap());
        assert!(tele_wt.online);
        assert_eq!(tele_wt.project, "Totopo27/hudr2");
        assert_eq!(tele_wt.obs_count, 1);
        assert!(tele_wt.enrolled);
        let handoff = tele_wt.last_handoff.as_ref().expect("debe cargar handoff");
        assert_ne!(
            handoff.relative_time, "nunca",
            "Unix epoch en created_at debe formatearse como tiempo relativo"
        );
        assert!(
            handoff.lines.first().map(String::as_str) == Some("Implementar T10 real"),
            "Debe saltar encabezados Markdown vacíos como '## Goal': {:?}",
            handoff.lines
        );

        let tele_mixed = read_engram_telemetry(mixed_dir.to_str().unwrap());
        assert!(tele_mixed.online);
        assert_eq!(tele_mixed.project, "MyMixedCase");
        assert_eq!(tele_mixed.obs_count, 1);

        // Case B: missing ENGRAM_DB_PATH keeps configured path and still probes :7437/ENGRAM_PORT daemon
        let missing_db = tmp.path().join("nonexistent-subdir").join("engram.db");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                if let Ok((mut stream, _)) = listener.accept() {
                    if stop_srv.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut buf = [0u8; 512];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = if req.contains("/health") {
                        r#"{"status":"ok"}"#
                    } else if req.contains("/sync/status") {
                        r#"{"phase":"synced","last_sync_at":"2026-11-25T18:00:00Z"}"#
                    } else {
                        "{}"
                    };
                    let resp = format!(
                        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        unsafe {
            std::env::set_var("ENGRAM_DB_PATH", missing_db.to_str().unwrap());
            std::env::set_var("ENGRAM_PORT", port.to_string());
        }
        clear_engram_cache();

        assert_eq!(
            hudr2::paths::resolve_engram_db_path(),
            missing_db,
            "resolve_engram_db_path debe respetar ENGRAM_DB_PATH aunque no exista todavía"
        );

        let tele_daemon_only = read_engram_telemetry(wt_dir.to_str().unwrap());
        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = srv.join();

        clear_engram_cache();
        unsafe {
            std::env::remove_var("ENGRAM_DB_PATH");
            std::env::remove_var("ENGRAM_PORT");
        }

        assert!(!tele_daemon_only.online);
        assert!(
            tele_daemon_only.daemon_online,
            "Debe sondear daemon de Engram aunque engram.db local no exista"
        );
        assert!(
            tele_daemon_only.sync_status.is_some(),
            "Debe obtener sync_status del daemon si responde /sync/status"
        );
    }

    #[test]
    fn test_engram_card_header_daemon_indicator_offline_row_and_theme() {
        use hudr2::models::{EngramTelemetry, HandoffSummary};
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;

        let mut st = AppState::new();
        st.snapshot.project_dir = "D:/work/hudr2-wt".to_string();
        st.snapshot.engram = EngramTelemetry {
            project: "Totopo27/hudr2".to_string(),
            online: true,
            daemon_online: true,
            obs_count: 12,
            enrolled: true,
            sync_status: Some("synced (hace 1m)".to_string()),
            last_handoff: Some(HandoffSummary {
                id: 99,
                created_at_epoch: Some(1_700_000_000),
                relative_time: "hace 5m".to_string(),
                lines: vec!["T10 Engram fix".to_string()],
            }),
        };

        for w in [32usize, 36, 48] {
            let out = ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Stack),
            );
            let eb = out
                .bounds
                .iter()
                .find(|b| b.id == "engram")
                .expect("debe existir CardBounds de engram");
            for line in &out.lines[eb.start_line..=eb.end_line] {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea Engram excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let raw = out.lines[eb.start_line..=eb.end_line].join("\n");
            let clean = ui::strip_ansi(&raw);
            let header_raw = &out.lines[eb.start_line];
            let header_clean = ui::strip_ansi(header_raw);
            assert!(
                !header_clean.contains("hudr2-wt"),
                "Header debe mostrar snap.engram.project y no folder crudo: {header_clean}"
            );
            assert!(
                header_raw.contains(&format!("{}\u{5e}", HERDR_TOKYO_NIGHT_DAY.mint))
                    || header_raw.contains(&format!("{}^", HERDR_TOKYO_NIGHT_DAY.mint)),
                "Header con daemon_online=true debe pintar '^' en mint: {header_clean}"
            );
            assert!(
                clean.contains("Servicio:") && clean.contains("daemon ok"),
                "Debe mostrar Servicio: daemon ok:\n{clean}"
            );
            assert!(
                raw.contains(HERDR_TOKYO_NIGHT_DAY.accent_primary)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.cyan)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_muted),
                "Card 8 Engram debe usar tokens del tema activo en ancho {w}"
            );
        }

        // Daemon offline + sync_status=None + DB offline
        st.snapshot.engram.online = false;
        st.snapshot.engram.daemon_online = false;
        st.snapshot.engram.sync_status = None;
        let off_out = ui::render_screen_tabbed(
            &st.snapshot,
            &[false; 13],
            None,
            None,
            &[],
            &HashSet::new(),
            48,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Stack),
        );
        let eb = off_out.bounds.iter().find(|b| b.id == "engram").unwrap();
        let off_raw = off_out.lines[eb.start_line..=eb.end_line].join("\n");
        let off_clean = ui::strip_ansi(&off_raw);
        let off_header_raw = &off_out.lines[eb.start_line];
        assert!(
            off_header_raw.contains(&format!("{}v", HERDR_TOKYO_NIGHT_DAY.text_dim)),
            "Header con daemon offline debe mostrar 'v' en text_dim: {}",
            ui::strip_ansi(off_header_raw)
        );
        assert!(
            off_clean.contains("Servicio:") && off_clean.contains("daemon off"),
            "Debe renderizar Servicio: daemon off aunque sync_status sea None:\n{off_clean}"
        );
        assert!(
            off_raw.contains(HERDR_TOKYO_NIGHT_DAY.coral),
            "DB offline debe usar coral del tema activo"
        );
    }

    #[test]
    fn test_ecosystem_semver_clean_version_offline_cache_backoff_and_go_major_path() {
        use hudr2::ecosystem::{
            UPSTREAM_CACHE_TTL_SECS, UpstreamCache, clean_version_output,
            clear_upstream_attempt_backoff, is_newer_version, is_upstream_cache_expired,
            merge_upstream_fetch_results, record_upstream_attempt, save_upstream_cache,
            should_run_upstream_check, update_cmd_for_tool_target, upstream_cache_path_for,
        };
        use std::collections::HashMap;
        use std::time::{SystemTime, UNIX_EPOCH};

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_upstream_attempt_backoff();

        // 1. SemVer 2.0.0 prerelease, trailing zeros, and invalid core rejection
        assert!(is_newer_version("v4.5.1-main.14f44d", "v4.5.1"));
        assert!(!is_newer_version("v4.5.1", "v4.5.1-rc.1"));
        assert!(is_newer_version("v1.0.0-rc.2", "v1.0.0-rc.10"));
        assert!(is_newer_version("v1.0.0-alpha.1", "v1.0.0-beta.1"));
        assert!(!is_newer_version("v1.0.0-beta.1", "v1.0.0-alpha.1"));
        assert!(!is_newer_version("v1.2", "v1.2.0"));
        assert!(!is_newer_version("v1.2.0", "v1.2"));
        assert!(is_newer_version("v1.2", "v1.2.1"));
        assert!(!is_newer_version("v1.foo.5", "v1.6.0"));
        assert!(!is_newer_version("v1.0.0", "v1.foo.5"));

        // 2. clean_version_output strips optional "version" keyword
        assert_eq!(
            clean_version_output("gentle-ai", "gentle-ai version 4.3.1"),
            "v4.3.1"
        );
        assert_eq!(
            clean_version_output("engram", "engram version v3.6.2"),
            "v3.6.2"
        );

        // 3. Offline cache handling + poisoned all-None cache expiration + retry backoff
        let all_none = vec![
            ("pi".to_string(), None),
            ("hudr2".to_string(), None),
            ("gentle-shell".to_string(), None),
            ("gentle-ai".to_string(), None),
            ("engram".to_string(), None),
            ("herdr".to_string(), None),
        ];
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let (merged_empty, should_persist_empty) =
            merge_upstream_fetch_results(all_none.clone(), None, now);
        assert!(!should_persist_empty);
        assert_eq!(merged_empty.last_checked_unix, 0);

        let mut old_versions = HashMap::new();
        old_versions.insert("pi".to_string(), Some("v1.5.0".to_string()));
        let old_cache = UpstreamCache {
            last_checked_unix: now.saturating_sub(120),
            versions: old_versions,
        };
        let (merged_old, should_persist_old) =
            merge_upstream_fetch_results(all_none.clone(), Some(&old_cache), now);
        assert!(!should_persist_old);
        assert_eq!(merged_old.last_checked_unix, old_cache.last_checked_unix);
        assert_eq!(
            merged_old.versions.get("pi").and_then(|v| v.as_deref()),
            Some("v1.5.0")
        );

        let mut partial = all_none;
        partial[4] = ("engram".to_string(), Some("v3.7.0".to_string()));
        let (merged_partial, should_persist_partial) =
            merge_upstream_fetch_results(partial, Some(&old_cache), now);
        assert!(should_persist_partial);
        assert_eq!(merged_partial.last_checked_unix, now);
        assert_eq!(
            merged_partial.versions.get("pi").and_then(|v| v.as_deref()),
            Some("v1.5.0")
        );
        assert_eq!(
            merged_partial
                .versions
                .get("engram")
                .and_then(|v| v.as_deref()),
            Some("v3.7.0")
        );

        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("hudr2.json");
        std::fs::write(&cfg, "{}").unwrap();
        let cache_path = upstream_cache_path_for(Some(&cfg));

        let mut poisoned_versions = HashMap::new();
        poisoned_versions.insert("pi".to_string(), None);
        poisoned_versions.insert("engram".to_string(), None);
        save_upstream_cache(
            &cache_path,
            &UpstreamCache {
                last_checked_unix: now,
                versions: poisoned_versions,
            },
        )
        .unwrap();
        assert!(
            is_upstream_cache_expired(Some(&cfg)),
            "Cache solo con None debe considerarse expirado aunque last_checked_unix sea reciente"
        );

        record_upstream_attempt();
        assert!(
            !should_run_upstream_check(Some(&cfg), true, false),
            "Backoff tras intento fallido debe evitar reintento automático inmediato"
        );
        assert!(
            should_run_upstream_check(Some(&cfg), true, true),
            "force=true (manual 'r' o toggle) debe omitir backoff cuando el caché está expirado"
        );

        save_upstream_cache(
            &cache_path,
            &UpstreamCache {
                last_checked_unix: now.saturating_sub(UPSTREAM_CACHE_TTL_SECS / 2),
                versions: old_cache.versions,
            },
        )
        .unwrap();
        assert!(
            !should_run_upstream_check(Some(&cfg), true, true),
            "Caché válido no expirado no debe disparar nuevo fetch"
        );
        clear_upstream_attempt_backoff();

        // 4. Dynamic Go major path for gentle-ai on Windows
        if cfg!(target_os = "windows") {
            let (bin5, args5) = update_cmd_for_tool_target("gentle-ai", Some("v5.1.0")).unwrap();
            assert_eq!(bin5, "go");
            assert_eq!(
                args5,
                vec![
                    "install",
                    "github.com/gentleman-programming/gentle-ai/v5/cmd/gentle-ai@latest"
                ]
            );
            let (bin4, args4) = update_cmd_for_tool_target("gentle-ai", Some("v4.9.0")).unwrap();
            assert_eq!(bin4, "go");
            assert_eq!(
                args4,
                vec![
                    "install",
                    "github.com/gentleman-programming/gentle-ai/v4/cmd/gentle-ai@latest"
                ]
            );
            let (_bin_none, args_none) = update_cmd_for_tool_target("gentle-ai", None).unwrap();
            assert_eq!(
                args_none,
                vec![
                    "install",
                    "github.com/gentleman-programming/gentle-ai/v4/cmd/gentle-ai@latest"
                ]
            );
        }
    }

    #[test]
    fn test_stack_tab4_assisted_flash_notice_wrapping_and_narrow_update_button_protection() {
        use hudr2::ecosystem::assisted_update_notice;
        use hudr2::models::{EcosystemTelemetry, ToolVersionInfo};
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;

        let mut st = AppState::new();
        st.snapshot.ecosystem = EcosystemTelemetry {
            tools: vec![
                ToolVersionInfo {
                    name: "hudr2".to_string(),
                    version: Some("v0.1.0".to_string()),
                    is_installed: true,
                    upstream_version: Some("v0.2.0".to_string()),
                    update_available: true,
                    ..Default::default()
                },
                ToolVersionInfo {
                    name: "gentle-shell".to_string(),
                    version: Some("v4.5.1-main.14f44d".to_string()),
                    is_installed: true,
                    upstream_version: Some("v4.7.0".to_string()),
                    update_available: true,
                    ..Default::default()
                },
            ],
        };
        let notice = assisted_update_notice("hudr2").unwrap();

        for w in [36usize, 48] {
            let out = ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                Some(notice),
                None,
                &[],
                &HashSet::new(),
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Stack),
            );
            for line in &out.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea en Tab 4 excede ancho {w}: {}",
                    ui::strip_ansi(line)
                );
            }
            let joined_words = out
                .lines
                .iter()
                .map(|l| ui::strip_ansi(l))
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            assert!(
                joined_words.contains("cargo install --git https://github.com/Totopo27/hudr2"),
                "Tab 4 debe envolver flash_notice completo en ancho {w}:\n{}",
                ui::strip_ansi(&out.lines.join("\n"))
            );
            let eb = out
                .bounds
                .iter()
                .find(|b| b.id == "ecosystem")
                .expect("debe existir CardBounds ecosystem");
            let stack_clean = ui::strip_ansi(&out.lines[eb.start_line..=eb.end_line].join("\n"));
            if w == 48 {
                assert!(
                    stack_clean.contains("[asistido]") && stack_clean.contains("[actualizar]"),
                    "Ancho 48 debe conservar [asistido] y [actualizar]:\n{stack_clean}"
                );
            } else {
                assert!(
                    stack_clean.contains("[\u{2191}]"),
                    "Ancho 36 debe conservar botón [↑] sin truncarse:\n{stack_clean}"
                );
            }
        }
    }

    #[test]
    fn test_personalizar_config_clearing_account_budgets_scroll_reset_edit_guards_and_herdr_toml() {
        use hudr2::sound::SoundMode;
        use hudr2::state::{ActiveTab, load_config, save_config};
        use hudr2::theme::parse_herdr_theme_name;
        use std::collections::HashSet;

        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("hudr2.json");
        std::fs::write(
            &cfg,
            r#"{
                "name": "OldLegacy",
                "title": "OldTitle",
                "sidebar_name": "Custom",
                "theme": "dracula",
                "account_budgets": {
                    "tavoclaude": {
                        "budget": 25.5,
                        "baseline_cost": 1.0,
                        "session_id": "s1"
                    }
                }
            }"#,
        )
        .unwrap();

        let loaded_initial = load_config(&cfg);
        assert_eq!(
            loaded_initial.account_budgets.get("tavoclaude"),
            Some(&25.5),
            "load_config debe leer account_budgets en formato objeto"
        );

        let mut hidden_with_personalizar = HashSet::new();
        hidden_with_personalizar.insert("personalizar".to_string());
        hidden_with_personalizar.insert("tarjetas".to_string());
        hidden_with_personalizar.insert("mcp".to_string());
        save_config(
            &cfg,
            &[false; 13],
            &hidden_with_personalizar,
            None,
            None,
            true,
            SoundMode::Bell,
            true,
        )
        .unwrap();

        let raw_saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(
            raw_saved.get("sidebar_name").is_none()
                && raw_saved.get("name").is_none()
                && raw_saved.get("title").is_none()
                && raw_saved.get("theme").is_none(),
            "save_config con None debe eliminar sidebar_name/name/title/theme del JSON: {raw_saved:?}"
        );
        let loaded_cleared = load_config(&cfg);
        assert_eq!(loaded_cleared.sidebar_name, None);
        assert_eq!(loaded_cleared.theme, None);
        assert!(!loaded_cleared.hidden.contains("personalizar"));
        assert!(loaded_cleared.hidden.contains("mcp"));

        // Scroll reset, 'n' auto-switch/expand, cancelación al cambiar tab y no-colapso en Tab 5
        let mut st = AppState::with_config(Some(cfg), None);
        st.scroll_offset = 6;
        assert!(st.switch_tab(ActiveTab::Codigo));
        assert_eq!(st.scroll_offset, 0, "switch_tab debe reiniciar scroll_offset");

        st.scroll_offset = 4;
        assert!(!st.toggle_tabbed());
        assert_eq!(st.scroll_offset, 0, "toggle_tabbed debe reiniciar scroll_offset");
        assert!(st.toggle_tabbed());

        st.switch_tab(ActiveTab::Sesion);
        st.collapsed_cards[12] = true;
        st.start_edit_sidebar_name();
        assert!(st.is_editing_sidebar_name);
        assert!(
            !st.collapsed_cards[12],
            "start_edit_sidebar_name debe expandir Personalizar"
        );
        assert_eq!(
            st.active_tab,
            ActiveTab::Ajustes,
            "start_edit_sidebar_name en vista con tabs debe cambiar a Tab Ajustes"
        );
        assert!(st.switch_tab(ActiveTab::Sesion));
        assert!(
            !st.is_editing_sidebar_name,
            "Cambiar fuera de Ajustes debe cancelar edición de nombre"
        );

        st.switch_tab(ActiveTab::Modelos);
        st.start_edit_balance("tavoclaude");
        assert!(st.is_editing_balance);
        assert!(st.switch_tab(ActiveTab::Stack));
        assert!(
            !st.is_editing_balance,
            "Cambiar fuera de Modelos debe cancelar edición de saldo"
        );

        st.switch_tab(ActiveTab::Ajustes);
        let tab5_out = ui::render_screen_tabbed(
            &st.snapshot,
            &st.collapsed_cards,
            None,
            None,
            &[],
            &st.hidden_cards,
            48,
            hudr2::theme::active_theme(),
            Some(ActiveTab::Ajustes),
        );
        st.card_bounds = tab5_out.bounds;
        st.last_click_instant = None;
        st.last_click_row = None;
        let pers_header = st
            .card_bounds
            .iter()
            .find(|b| b.id == "personalizar" && b.action_type.is_none())
            .expect("debe existir CardBounds de personalizar")
            .start_line;
        assert_eq!(
            st.handle_mouse_click(pers_header, 0),
            None,
            "Clic simple en Personalizar dentro de Tab Ajustes no debe colapsarla"
        );
        assert!(!st.collapsed_cards[12]);

        // parse_herdr_theme_name con coincidencia exacta de clave `name`
        assert_eq!(
            parse_herdr_theme_name("[theme]\nnamespace = \"wrong\"\nname = \"tokyo-night\"\n")
                .as_deref(),
            Some("tokyo-night")
        );
        assert_eq!(
            parse_herdr_theme_name("[theme]\nnamespace = \"wrong\"\n"),
            None
        );
    }

    #[test]
    fn test_personalizar_theme_narrow_fit_tab_bar_56_58_empty_tab_footer_and_once_no_persist() {
        use hudr2::config::{AMBER, CORAL, MINT, TEXT_DIM, TEXT_MUTED, TEXT_PRIMARY};
        use hudr2::state::ActiveTab;
        use hudr2::theme::HERDR_TOKYO_NIGHT_DAY;
        use std::collections::HashSet;

        let mut st = AppState::new();
        st.snapshot.sidebar_name = Some("Mi Workspace Personalizado".to_string());
        st.snapshot.theme_name = Some("catppuccin-latte".to_string());
        st.hidden_cards.insert("mcp".to_string());

        for w in [32usize, 36, 42, 48, 56, 57, 58, 60, 63] {
            let out = ui::render_screen_tabbed(
                &st.snapshot,
                &st.collapsed_cards,
                None,
                None,
                &[],
                &st.hidden_cards,
                w,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Ajustes),
            );
            for line in &out.lines {
                assert!(
                    ui::string_width(line) <= w,
                    "Línea en Tab 5 ancho {w} desborda: {}",
                    ui::strip_ansi(line)
                );
            }
            let raw = out.lines.join("\n");
            let clean = ui::strip_ansi(&raw);
            if w >= 36 {
                assert!(
                    clean.contains("[editar >]"),
                    "Debe conservar [editar >] en ancho {w}:\n{clean}"
                );
                assert!(
                    clean.contains("[x] activo (3h)") || clean.contains("[ ] apagado"),
                    "Debe conservar botón Updates en ancho {w}:\n{clean}"
                );
            }
            if w >= 42 {
                assert!(
                    clean.contains("[cambiar >]"),
                    "Debe conservar [cambiar >] en ancho {w}:\n{clean}"
                );
            }
            assert!(
                raw.contains(HERDR_TOKYO_NIGHT_DAY.mint)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_primary)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_dim)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.text_muted)
                    && raw.contains(HERDR_TOKYO_NIGHT_DAY.accent_primary),
                "Card 12 + Footer debe usar paleta del tema activo en ancho {w}"
            );
            for dark_tok in [TEXT_DIM, TEXT_MUTED, TEXT_PRIMARY, MINT, AMBER, CORAL] {
                assert!(
                    !raw.contains(dark_tok),
                    "Card 12 / Footer no debe filtrar constante oscura hardcodeada en ancho {w}"
                );
            }
        }

        // Footers en edición de saldo, edición de nombre y modo vertical
        st.snapshot.is_editing_balance = true;
        let bal_footer_out = ui::render_screen_tabbed(
            &st.snapshot,
            &[false; 13],
            None,
            None,
            &[],
            &HashSet::new(),
            48,
            &HERDR_TOKYO_NIGHT_DAY,
            Some(ActiveTab::Modelos),
        );
        let bal_raw = bal_footer_out.lines.join("\n");
        assert!(
            ui::strip_ansi(&bal_raw).contains("Enter: guardar")
                && bal_raw.contains(HERDR_TOKYO_NIGHT_DAY.amber),
            "Edición de saldo debe mostrar footer Enter: guardar en amber del tema"
        );
        st.snapshot.is_editing_balance = false;

        st.snapshot.is_editing_name = true;
        let name_36 = ui::strip_ansi(
            &ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                36,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Ajustes),
            )
            .lines
            .join("\n"),
        );
        assert!(
            name_36.contains("[Enter|Esc]"),
            "Edición de nombre en ancho 36 debe mantener [Enter|Esc]:\n{name_36}"
        );
        let name_48 = ui::strip_ansi(
            &ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                48,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Ajustes),
            )
            .lines
            .join("\n"),
        );
        assert!(name_48.contains("Nombre  > "));
        st.snapshot.is_editing_name = false;

        let vert_clean = ui::strip_ansi(
            &ui::render_screen_tabbed(
                &st.snapshot,
                &[true; 13],
                None,
                None,
                &[],
                &HashSet::new(),
                56,
                &HERDR_TOKYO_NIGHT_DAY,
                None,
            )
            .lines
            .join("\n"),
        );
        assert!(
            vert_clean.contains("t: pers") && !vert_clean.contains("p: pers"),
            "Footer vertical debe indicar 't: pers' y nunca 'p: pers':\n{vert_clean}"
        );

        // Pestaña vacía muestra hint útil en vez de pantalla en blanco
        let mut all_stack_hidden = HashSet::new();
        all_stack_hidden.insert("engram".to_string());
        all_stack_hidden.insert("ecosystem".to_string());
        let empty_tab_clean = ui::strip_ansi(
            &ui::render_screen_tabbed(
                &st.snapshot,
                &[false; 13],
                None,
                None,
                &[],
                &all_stack_hidden,
                48,
                &HERDR_TOKYO_NIGHT_DAY,
                Some(ActiveTab::Stack),
            )
            .lines
            .join("\n"),
        );
        assert!(
            empty_tab_clean.contains("Sin tarjetas visibles"),
            "Pestaña con todas las cards ocultas debe mostrar aviso claro:\n{empty_tab_clean}"
        );

        // --once --name no debe sobreescribir hudr2.json y --help debe listar --theme y --name
        let exe = env!("CARGO_BIN_EXE_hudr2");
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("hudr2.json");
        std::fs::write(&cfg, r#"{"sidebar_name":"Persisted"}"#).unwrap();

        let once_out = std::process::Command::new(exe)
            .args([
                "--once",
                "--cwd",
                tmp.path().to_str().unwrap(),
                "--config",
                cfg.to_str().unwrap(),
                "--name",
                "EphemeralTest",
            ])
            .output()
            .expect("falló --once --name");
        assert!(once_out.status.success());
        let stdout_once = String::from_utf8_lossy(&once_out.stdout);
        assert!(
            stdout_once.contains(":: EphemeralTest ::"),
            "Salida --once --name debe renderizar nombre temporal"
        );
        let persisted_after = std::fs::read_to_string(&cfg).unwrap();
        assert!(
            persisted_after.contains("Persisted") && !persisted_after.contains("EphemeralTest"),
            "--once --name no debe persistir cambios en hudr2.json: {persisted_after}"
        );

        let help_out = std::process::Command::new(exe)
            .arg("--help")
            .output()
            .expect("falló --help");
        let help_text = String::from_utf8_lossy(&help_out.stdout);
        let usage_line = help_text.lines().next().unwrap_or("");
        assert!(
            usage_line.contains("--theme") && usage_line.contains("--name"),
            "Línea de uso en --help debe listar --theme y --name: {usage_line}"
        );
    }
}
