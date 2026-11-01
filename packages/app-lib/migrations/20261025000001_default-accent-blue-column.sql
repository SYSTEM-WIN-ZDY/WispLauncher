-- SQLite has no ALTER COLUMN ... SET DEFAULT syntax, so the accent_color column
-- default is changed by rebuilding the settings table with the new default baked
-- into the column definition. Every other column and the CHECK constraints are
-- copied verbatim from the current schema; existing rows carry over unchanged.
CREATE TABLE settings_new_accent_default (
	id INTEGER NOT NULL CHECK (id = 0),
	max_concurrent_downloads INTEGER NOT NULL DEFAULT 10,
	max_concurrent_writes INTEGER NOT NULL DEFAULT 10,
	theme TEXT NOT NULL DEFAULT 'dark',
	default_page TEXT NOT NULL DEFAULT 'home',
	collapsed_navigation INTEGER NOT NULL DEFAULT TRUE,
	advanced_rendering INTEGER NOT NULL DEFAULT TRUE,
	native_decorations INTEGER NOT NULL DEFAULT FALSE,
	telemetry INTEGER NOT NULL DEFAULT FALSE,
	discord_rpc INTEGER NOT NULL DEFAULT TRUE,
	developer_mode INTEGER NOT NULL DEFAULT FALSE,
	onboarded INTEGER NOT NULL DEFAULT FALSE,
	extra_launch_args JSONB NOT NULL,
	custom_env_vars JSONB NOT NULL,
	mc_memory_max INTEGER NOT NULL DEFAULT 2048,
	mc_force_fullscreen INTEGER NOT NULL DEFAULT FALSE,
	mc_game_resolution_x INTEGER NOT NULL DEFAULT 854,
	mc_game_resolution_y INTEGER NOT NULL DEFAULT 480,
	hide_on_process_start INTEGER NOT NULL DEFAULT FALSE,
	hook_pre_launch TEXT NULL,
	hook_wrapper TEXT NULL,
	hook_post_exit TEXT NULL,
	custom_dir TEXT NULL,
	prev_custom_dir TEXT NULL,
	migrated INTEGER NOT NULL DEFAULT FALSE,
	personalized_ads INTEGER NOT NULL DEFAULT TRUE,
	toggle_sidebar INTEGER NOT NULL DEFAULT FALSE,
	feature_flags JSONB NOT NULL DEFAULT '{}',
	hide_nametag_skins_page INTEGER NOT NULL DEFAULT 0 CHECK (hide_nametag_skins_page IN (0, 1)),
	skipped_update TEXT NULL,
	pending_update_toast_for_version TEXT NULL,
	auto_download_updates INT NULL,
	version INTEGER NOT NULL DEFAULT 1,
	locale TEXT NOT NULL DEFAULT '',
	accent_color TEXT NOT NULL DEFAULT 'blue',
	custom_background_path TEXT NULL,
	custom_background_blur INTEGER NOT NULL DEFAULT 12 CHECK (custom_background_blur BETWEEN 0 AND 40),
	custom_background_opacity INTEGER NOT NULL DEFAULT 65 CHECK (custom_background_opacity BETWEEN 10 AND 100),
	use_minecraft_mirror INTEGER NOT NULL DEFAULT FALSE,
	use_modrinth_mirror INTEGER NOT NULL DEFAULT FALSE,
	use_curseforge_mirror INTEGER NOT NULL DEFAULT TRUE,
	auto_concurrent_downloads INTEGER NOT NULL DEFAULT TRUE,
	minecraft_metadata_source TEXT NOT NULL DEFAULT 'auto' CHECK (
		minecraft_metadata_source IN ('auto', 'official_only', 'mirror_preferred', 'official_preferred')
	),
	minecraft_file_source TEXT NOT NULL DEFAULT 'auto' CHECK (
		minecraft_file_source IN ('auto', 'official_only', 'mirror_preferred', 'official_preferred')
	),
	modrinth_source TEXT NOT NULL DEFAULT 'auto' CHECK (
		modrinth_source IN ('auto', 'official_only', 'mirror_preferred', 'official_preferred')
	),
	curseforge_source TEXT NOT NULL DEFAULT 'auto' CHECK (
		curseforge_source IN ('auto', 'official_only', 'mirror_preferred', 'official_preferred')
	),
	onboarding_version INTEGER NOT NULL DEFAULT 0,
	onboarding_instance_tour_completed INTEGER NOT NULL DEFAULT TRUE,
	sidebar_instance_count INTEGER NOT NULL DEFAULT 0,
	mc_memory_auto INTEGER NOT NULL DEFAULT FALSE,
	mc_memory_optimize INTEGER NOT NULL DEFAULT FALSE,
	auto_set_java_high_performance_mode INTEGER NOT NULL DEFAULT TRUE,
	transparent_background INTEGER NOT NULL DEFAULT FALSE,
	transparent_background_opacity INTEGER NOT NULL DEFAULT 55,
	transparent_background_blur INTEGER NOT NULL DEFAULT FALSE,
	home_layout TEXT NOT NULL DEFAULT 'standard' CHECK (home_layout IN ('standard', 'minimal')),
	minimal_home_instance_id TEXT NULL REFERENCES instances(id) ON DELETE SET NULL,
	auto_hide_downloads_button INTEGER NOT NULL DEFAULT FALSE,
	home_widgets JSONB NULL,
	mojang_auth_source TEXT NOT NULL DEFAULT 'auto' CHECK (
		mojang_auth_source IN ('auto', 'official_only', 'mirror_preferred', 'official_preferred')
	),
	terracotta_public_nodes JSONB NOT NULL DEFAULT '["wss://center.node.1tmc.top"]',
	telemetry_consent_version INTEGER NOT NULL DEFAULT 0,
	download_engine TEXT NOT NULL DEFAULT 'xmcl',
	bypass_curseforge_download_restrictions INTEGER NOT NULL DEFAULT TRUE,
	proxy_mode TEXT NOT NULL DEFAULT 'system' CHECK (proxy_mode IN ('none', 'system', 'custom')),
	proxy_url TEXT NOT NULL DEFAULT '',
	proxy_username TEXT NOT NULL DEFAULT '',
	proxy_password TEXT NOT NULL DEFAULT '',
	enter_lightweight_mode_on_game_launch INTEGER NOT NULL DEFAULT FALSE,
	close_behavior TEXT NOT NULL DEFAULT 'ask' CHECK (
		close_behavior IN ('ask', 'close', 'lightweight')
	),
	mc_maximize_window INTEGER NOT NULL DEFAULT FALSE,
	log_level TEXT NOT NULL DEFAULT 'trace' CHECK (
		log_level IN ('error', 'warn', 'info', 'debug', 'trace')
	),
	sync_features_across_devices INTEGER NOT NULL DEFAULT FALSE,
	show_files_tab_in_instances INTEGER NOT NULL DEFAULT TRUE CHECK (show_files_tab_in_instances IN (0, 1)),
	show_worlds_tab_in_instances INTEGER NOT NULL DEFAULT TRUE CHECK (show_worlds_tab_in_instances IN (0, 1)),
	show_screenshots_tab_in_instances INTEGER NOT NULL DEFAULT FALSE CHECK (show_screenshots_tab_in_instances IN (0, 1)),
	show_skin_selector_in_sidebar INTEGER NOT NULL DEFAULT TRUE CHECK (show_skin_selector_in_sidebar IN (0, 1)),
	ignore_ssl_errors INTEGER NOT NULL DEFAULT FALSE CHECK (ignore_ssl_errors IN (0, 1)),
	home_widget_background_opacity INTEGER NOT NULL DEFAULT 100,
	hidden_nav_items TEXT NOT NULL DEFAULT '[]',
	custom_window_title_enabled INTEGER NOT NULL DEFAULT FALSE,
	default_window_title TEXT NOT NULL DEFAULT 'Minecraft',
	custom_background_component_opacity INTEGER NOT NULL DEFAULT 100,
	ui_font TEXT,
	mono_font TEXT,
	backup_repository_path TEXT,
	allow_external_scheme INTEGER NOT NULL DEFAULT TRUE,
	allow_privileged_scheme INTEGER NOT NULL DEFAULT FALSE,
	doh_enabled INTEGER NOT NULL DEFAULT TRUE CHECK (doh_enabled IN (0, 1)),
	doh_server TEXT NOT NULL DEFAULT 'https://doh.pub/dns-query',
	resource_chinese_filenames INTEGER NOT NULL DEFAULT 1 CHECK (resource_chinese_filenames IN (0, 1)),
	resource_preserve_filenames INTEGER NOT NULL DEFAULT 1 CHECK (resource_preserve_filenames IN (0, 1)),
	curseforge_api_key TEXT NOT NULL DEFAULT '',
	PRIMARY KEY (id)
);

INSERT INTO settings_new_accent_default
SELECT * FROM settings;

DROP TABLE settings;
ALTER TABLE settings_new_accent_default RENAME TO settings;
