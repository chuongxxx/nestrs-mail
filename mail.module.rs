use crate::MailService;
use nest_core::{
    injector::instance_wrapper::InjectionToken,
    interfaces::module_definition_interface::{ModuleDefinition, ModuleMetadata, NativeProvider},
};
use std::sync::Arc;

#[derive(Default)]
pub struct MailModule;

impl MailModule {
    pub fn for_root(mail: MailService) -> ModuleDefinition {
        let mut module = ModuleMetadata::new::<Self>("MailModule");
        let token = InjectionToken::of::<MailService>();
        module.providers.push(NativeProvider::value(
            token.clone(),
            "MailService",
            Arc::new(mail),
        ));
        module.exports.push(token);
        ModuleDefinition::dynamic_module(module)
    }
}
