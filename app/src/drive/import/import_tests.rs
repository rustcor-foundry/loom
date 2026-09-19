use warp_core::ui::appearance::Appearance;
use warpui::App;

use crate::{
    cloud_object::model::persistence::CloudModel,
    network::NetworkStatus,
    server::{cloud_objects::update_manager::UpdateManager, sync_queue::SyncQueue},
    workspaces::{team_tester::TeamTesterStatus, user_workspaces::UserWorkspaces},
    GlobalResourceHandles, GlobalResourceHandlesProvider,
};

use super::expand_dirs;

#[test]
fn test_expand_directories() {
    App::test((), |mut app| async move {
        app.update(crate::settings::init_and_register_user_preferences);

        let global_resource_handles = GlobalResourceHandles::mock(&mut app);
        app.add_singleton_model(|_| GlobalResourceHandlesProvider::new(global_resource_handles));
        app.add_singleton_model(CloudModel::mock);
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(|_| Appearance::mock());
        app.add_singleton_model(|_| NetworkStatus::new());
        app.add_singleton_model(SyncQueue::mock);
        app.add_singleton_model(TeamTesterStatus::mock);
        app.add_singleton_model(UpdateManager::mock);

        let temp_root = tempfile::TempDir::new().expect("create import test directory");
        let directory = temp_root.path().join("integration");
        let data_directory = directory.join("tests").join("data");
        std::fs::create_dir_all(&data_directory).expect("create nested import directories");
        std::fs::write(directory.join("tests").join("notebook.md"), "# Fixture")
            .expect("write top-level import fixture");
        std::fs::write(data_directory.join("workflow.yaml"), "name: fixture")
            .expect("write nested import fixture");

        // Open a folder and verify we could expand it into the correct folder tree structure.
        assert_eq!(
            warpui::r#async::block_on(expand_dirs([directory].into_iter().collect())).debug_print(),
            "(integration(tests(data(workflow), notebook)))"
        );
    });
}
