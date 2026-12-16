use crate::{MailOptions, MailService};
use nest_core::{
    injector::instance_wrapper::InjectionToken,
    interfaces::module_definition_interface::{
        AsyncModuleOptions, ModuleDefinition, ModuleMetadata, NativeInjectable, NativeProvider,
    },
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
    pub fn for_root_async(options: AsyncModuleOptions<MailOptions>) -> ModuleDefinition {
        let mut module = ModuleMetadata::new::<Self>("MailModule");
        module.providers.push(MailService::provider());
        module.exports.push(InjectionToken::of::<MailService>());
        module.registerAsync(InjectionToken::of::<MailOptions>(), options)
    }

    #[allow(non_snake_case)]
    pub fn forRootAsync(options: AsyncModuleOptions<MailOptions>) -> ModuleDefinition {
        Self::for_root_async(options)
    }
}
