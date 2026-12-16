# NestRS Mail

The Cargo package is `nestrs-nest-mail`; its Rust library is `nest_mail`. The
existing `MailService::new`, `MailModule::for_root`, `render_html` (MiniJinja)
and `send(SendMail)` paths are retained.

## Async configuration and named mail

Import the module exporting an application configuration provider, then
inject it into the async factory:

```rust,ignore
#[Module(imports = [MailModule::forRootAsync({
    imports: [ConfigModule],
    inject: [MailConfig],
    useFactory: async move |cfg: Arc<MailConfig>| {
        let mut templates = MailTemplates::default();
        templates.register_partial("header", "<h1>{{brand}}</h1>")
            .expect("valid application template");
        templates.register_template("auth/verify", "{{> header}}<p>{{name}}</p>")
            .expect("valid application template");
        MailOptions {
            from: cfg.default_sender.clone(),
            transport: Arc::new(JsonTransport), // explicit no-network mode
            templates,
        }
    },
})])]
struct AppModule;
```

Inject `Arc<MailService>` into consumers. Send named templates with
`send_mail` (also `sendMail`):

```rust,ignore
let receipt = mailer.send_mail(SendTemplateMail {
    from: None, // use the configured default; set Some(mailbox) to override
    to: vec!["recipient@example.test".parse()?],
    subject: "Verify email".into(),
    text: Some("Verify your email.".into()),
    template: "auth/verify".into(),
    context: serde_json::json!({"brand":"Example","name":"Ada"}),
}).await?;
```

Named templates use strict Handlebars mode: a missing field or named partial
fails before contacting the transport. Standard escaped interpolation and
nested partials are supported. Register trusted application assets as names
rather than accepting arbitrary paths or templates from requests. Do not use
raw Handlebars output for untrusted data. Templates and context keys remain
application-owned; there is no default branding or built-in auth template.

Pass a configured TLS-capable Lettre `AsyncSmtpTransport<Tokio1Executor>`
in `MailOptions.transport` for SMTP. Plaintext SMTP is used only in the
disposable loopback test. SMTP acceptance is not inbox delivery. The explicit
`JsonTransport` returns JSON with the envelope and formatted MIME bytes
instead of contacting any server. Treat the receipt as sensitive, since it may
include private context or reset links; do not log it by default.

`MailTransport` is a seam for application-defined transports. This release
does not provide Gmail OAuth REST, Nodemailer's exact JSON schema, named
transport selection, per-recipient accepted/rejected lists, or support for
NestJS Mailer's `useClass`/`useExisting` factories. The legacy `MailError` is unchanged. The named-template API returns
`NativeMailerError` for detailed render and custom transport failures.

## Verify and release

```sh
cargo test --locked --all-features --all-targets
cargo package --locked
```

The suite uses published Core 0.2.3 and disposable localhost SMTP, with no mail
provider credentials. A green merge to the upstream main branch can publish
the crate using crates.io Trusted Publishing and `release.yml` (no long-lived
registry token).
