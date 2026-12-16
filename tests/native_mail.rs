use nest_core::{
    Injectable, Module, NestFactory, NestFactoryOptions, injector::instance_wrapper::InjectionToken,
};
use nest_mail::{
    AsyncSmtpTransport, JsonTransport, MailModule, MailOptions, MailReceipt, MailService,
    MailTemplates, MailTransport, NativeMailerError, SendTemplateMail, Tokio1Executor,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[derive(Default)]
struct FixtureConfig;
#[Injectable]
impl FixtureConfig {}

#[derive(Default)]
#[Module(providers=[FixtureConfig], exports=[FixtureConfig])]
struct ConfigModule;

fn options(transport: Arc<dyn MailTransport>) -> MailOptions {
    let mut templates = MailTemplates::default();
    templates
        .register_partial("nav", "<nav>{{brand}}</nav>")
        .unwrap();
    templates
        .register_partial("header", "<header>{{> nav}}</header>")
        .unwrap();
    templates
        .register_partial("footer", "<footer>{{year}}</footer>")
        .unwrap();
    templates
        .register_template("auth/verify", "{{> header}}\n<p>{{name}}</p>\n{{> footer}}")
        .unwrap();
    MailOptions {
        from: "default@example.test".parse().unwrap(),
        transport,
        templates,
    }
}

fn input(context: Value) -> SendTemplateMail<Value> {
    SendTemplateMail {
        from: None,
        to: vec!["recipient@example.test".parse().unwrap()],
        subject: "Fixture subject".into(),
        text: Some("Fixture plain text".into()),
        template: "auth/verify".into(),
        context,
    }
}

fn context() -> Value {
    json!({"brand": "Synthetic fixture", "year": 2026, "name": "<b>A&B</b>"})
}

#[derive(Default)]
#[Module(imports = [MailModule::forRootAsync({
    imports: [ConfigModule],
    inject: [FixtureConfig],
    useFactory: async move |_cfg: Arc<FixtureConfig>| {
        tokio::task::yield_now().await;
        options(Arc::new(JsonTransport))
    },
})])]
struct AppModule;

#[tokio::test]
async fn native_async_factory_imports_config_and_json_does_not_send() {
    let app = NestFactory::createApplicationContext(AppModule, NestFactoryOptions::default())
        .await
        .unwrap();
    let service = app
        .get(&InjectionToken::of::<MailService>(), None)
        .unwrap()
        .one()
        .unwrap()
        .downcast::<MailService>()
        .unwrap();
    let mail = input(context());
    let MailReceipt::Json(result) = service.sendMail(mail).await.unwrap() else {
        panic!("expected JSON no-send")
    };
    assert_eq!(result["envelope"]["from"], "default@example.test");
    assert_eq!(result["envelope"]["to"][0], "recipient@example.test");
    let mime: Vec<u8> = serde_json::from_value(result["mime"].clone()).unwrap();
    assert!(String::from_utf8_lossy(&mime).contains("&lt;b&gt;A&amp;B&lt;/b&gt;"));
    let mut mail = input(context());
    mail.from = Some("override@example.test".parse().unwrap());
    let MailReceipt::Json(result) = service.send_mail(mail).await.unwrap() else {
        panic!()
    };
    assert_eq!(result["envelope"]["from"], "override@example.test");
    app.close(None).await.unwrap();
}

async fn smtp_capture(listener: TcpListener) -> (Vec<String>, String) {
    let (socket, _) = listener.accept().await.unwrap();
    let (read, mut write) = socket.into_split();
    let mut reader = BufReader::new(read);
    write
        .write_all(b"220 local.test ESMTP fixture\r\n")
        .await
        .unwrap();
    let mut commands = vec![];
    let mut payload = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
        commands.push(line.clone());
        let name = line.split_ascii_whitespace().next().unwrap();
        match name {
            "EHLO" | "HELO" => write
                .write_all(b"250-local.test\r\n250 8BITMIME\r\n")
                .await
                .unwrap(),
            "MAIL" | "RCPT" => write.write_all(b"250 OK\r\n").await.unwrap(),
            "DATA" => {
                write.write_all(b"354 continue\r\n").await.unwrap();
                loop {
                    line.clear();
                    assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
                    if line == ".\r\n" {
                        break;
                    }
                    payload.push_str(&line);
                }
                write.write_all(b"250 accepted\r\n").await.unwrap();
                break;
            }
            _ => panic!("unexpected command {name}"),
        }
    }
    (commands, payload)
}

#[tokio::test]
async fn real_smtp_uses_mime_and_strict_render_errors_do_not_connect() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let smtp = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous("127.0.0.1")
        .port(listener.local_addr().unwrap().port())
        .build();
    use nest_core::interfaces::module_definition_interface::{
        AsyncModuleOptions, ModuleDefinition, ModuleMetadata,
    };
    let transport: Arc<dyn MailTransport> = Arc::new(smtp);
    let mut root = ModuleMetadata::new::<AppModule>("SmtpFixture");
    root.imports
        .push(MailModule::for_root_async(AsyncModuleOptions {
            imports: vec![],
            inject: vec![],
            provideInjectionTokensFrom: vec![],
            providers: vec![],
            useFactory: Arc::new(move |_| {
                let transport = transport.clone();
                Box::pin(async move { Ok(options(transport)) })
            }),
        }));
    let app = NestFactory::createApplicationContext(
        ModuleDefinition::dynamic_module(root),
        NestFactoryOptions::default(),
    )
    .await
    .unwrap();
    let service = app
        .get(&InjectionToken::of::<MailService>(), None)
        .unwrap()
        .one()
        .unwrap()
        .downcast::<MailService>()
        .unwrap();
    assert!(matches!(
        service
            .send_mail(input(json!({"brand":"Fixture","year":2026})))
            .await,
        Err(NativeMailerError::NamedRender(_))
    ));
    assert!(
        timeout(Duration::from_millis(80), listener.accept())
            .await
            .is_err()
    );
    let capture = tokio::spawn(smtp_capture(listener));
    assert!(matches!(
        timeout(Duration::from_secs(10), service.send_mail(input(context())))
            .await
            .unwrap()
            .unwrap(),
        MailReceipt::SmtpAccepted
    ));
    let (commands, mime) = capture.await.unwrap();
    assert!(
        commands
            .iter()
            .any(|s| s.starts_with("MAIL FROM:<default@example.test>"))
    );
    assert!(
        commands
            .iter()
            .any(|s| s.starts_with("RCPT TO:<recipient@example.test>"))
    );
    for expect in [
        "Subject: Fixture subject",
        "multipart/alternative",
        "text/plain",
        "text/html",
        "Fixture plain text",
        "<header><nav>Synthetic fixture</nav></header>",
        "&lt;b&gt;A&amp;B&lt;/b&gt;",
        "<footer>2026</footer>",
    ] {
        assert!(mime.contains(expect), "missing {expect}");
    }
    app.close(None).await.unwrap();
}
