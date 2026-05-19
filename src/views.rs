use askama::Template;
use pulldown_cmark::{Options, Parser, html};

use crate::{
    i18n::{UiLang, home_text, results_text},
    models::AppState,
    utils::escape_html,
};

const README_CS: &str = include_str!("../README-cs.md");
const README_EN: &str = include_str!("../README.md");

// ---------------------------------------------------------------------------
// Home page
// ---------------------------------------------------------------------------
#[derive(Template)]
#[template(path = "home.html", escape = "none")]
struct HomeTemplate {
    html_lang: String,
    title: String,
    kicker: String,
    heading: String,
    description: String,
    more_label: String,
    create_button: String,
    example_label: String,
    example_body: String,
    new_session_label: String,
    guide_label: String,
    guide_intro: String,
    guide_step_1: String,
    guide_step_2: String,
    guide_step_3: String,
    docs_title: String,
    docs_summary: String,
    docs_body: String,
    session_creation_failed: String,
    error_prefix: String,
    code_label: String,
    domain_label: String,
    results_label: String,
    api_label: String,
    expires_label: String,
}

pub fn render_home_page(state: &AppState, lang: UiLang) -> String {
    let t = home_text(lang);
    let docs_title = match lang {
        UiLang::Cs => "README a dokumentace",
        UiLang::En => "README and documentation",
    };
    let docs_summary = match lang {
        UiLang::Cs => "Zobrazit README",
        UiLang::En => "Show README",
    };

    let ttl_minutes = (state.session_ttl.as_secs() + 59) / 60;
    let description = match lang {
        UiLang::Cs => format!(
            "Server vám připraví dočasnou subdoménu pod {}, kterou na následujících {} minut zadáte své meteostanici jako cílový server. Každý request, který stanice pošle, server zachytí a ukáže metodu, cestu, port, SSL/non-SSL routu, odhadnutý protokol (PWS/WU vs. WSLink) i celý payload. Nic se neukládá na disk – jakmile session vyprší, data zmizí.",
            state.base_domain,
            ttl_minutes
        ),
        UiLang::En => format!(
            "The server prepares a temporary subdomain under {} which you set as the upload target in your weather station for the next {} minutes. Every request the station sends is captured – you see method, path, port, SSL/non-SSL route, the detected protocol (PWS/WU vs. WSLink) and the full payload. Nothing is written to disk – the data disappears as soon as the session expires.",
            state.base_domain,
            ttl_minutes
        ),
    };

    let template = HomeTemplate {
        html_lang: t.html_lang.to_string(),
        title: escape_html(t.title),
        kicker: escape_html(t.kicker),
        heading: escape_html(t.heading),
        description: escape_html(&description),
        more_label: escape_html(t.more_label),
        create_button: escape_html(t.create_button),
        example_label: escape_html(t.example_label),
        example_body: escape_html(&t.example_body.replace("{base_domain}", &state.base_domain)),
        new_session_label: escape_html(t.new_session_label),
        guide_label: escape_html(t.guide_label),
        guide_intro: escape_html(t.guide_intro),
        guide_step_1: escape_html(
            &t.guide_step_1.replace("{ttl_minutes}", &ttl_minutes.to_string()),
        ),
        guide_step_2: escape_html(t.guide_step_2),
        guide_step_3: escape_html(t.guide_step_3),
        docs_title: escape_html(docs_title),
        docs_summary: escape_html(docs_summary),
        docs_body: render_markdown(readme_for_lang(lang)),
        session_creation_failed: escape_html(t.session_creation_failed),
        error_prefix: escape_html(t.error_prefix),
        code_label: escape_html(t.code_label),
        domain_label: escape_html(t.domain_label),
        results_label: escape_html(t.results_label),
        api_label: escape_html(t.api_label),
        expires_label: escape_html(t.expires_label),
    };

    template.render().unwrap()
}

// ---------------------------------------------------------------------------
// Results page
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "results.html", escape = "none")]
struct ResultsTemplate {
    html_lang: String,
    page_title_prefix: String,
    kicker: String,
    recommendations_label: String,
    recommendations_intro: String,
    recommendation_no_data: String,
    recommendation_mixed_protocols: String,
    recommendation_wslink_enable: String,
    recommendation_pws_disable: String,
    recommendation_ssl_proxy: String,
    recommendation_plain_http: String,
    recommendation_path_copy: String,
    docs_title: String,
    docs_summary: String,
    docs_body: String,
    code_label: String,
    expires_label: String,
    request_count_label: String,
    last_seen_label: String,
    loading: String,
    unknown: String,
    time_label: String,
    method_label: String,
    path_label: String,
    detection_label: String,
    forwarded_proto_label: String,
    port_label: String,
    remote_addr_label: String,
    content_type_label: String,
    host_label: String,
    body_bytes_label: String,
    query_string_label: String,
    parsed_fields_label: String,
    raw_body_label: String,
    relevant_headers_label: String,
    no_parsed_fields: String,
    empty_body: String,
    no_query_string: String,
    no_headers: String,
    home_link_label: String,
    copy_label: String,
    copied_label: String,
    send_test_request_label: String,
    test_request_sending_label: String,
    test_request_sent_label: String,
    test_request_failed_label: String,
    waiting_for_data_label: String,
    session_expired_banner: String,
    offline_label: String,
    detected_label: String,
    recommendations_actions_label: String,
    chip_protocol_wslink: String,
    chip_protocol_pws: String,
    chip_protocol_mixed: String,
    chip_route_ssl: String,
    chip_route_plain: String,
    event_number_prefix: String,
    // page-specific
    code: String,
    hostname: String,
    api_path: String,
}

pub fn render_results_page(base_domain: &str, code: &str, api_path: &str, lang: UiLang) -> String {
    let t = results_text(lang);
    let docs_title = match lang {
        UiLang::Cs => "README a dokumentace",
        UiLang::En => "README and documentation",
    };
    let docs_summary = match lang {
        UiLang::Cs => "Zobrazit README",
        UiLang::En => "Show README",
    };

    let code = escape_html(code);
    let hostname = escape_html(&format!("{code}.{base_domain}"));
    let api_path = escape_html(api_path);

    let template = ResultsTemplate {
        html_lang: t.html_lang.to_string(),
        page_title_prefix: escape_html(t.page_title_prefix),
        kicker: escape_html(t.kicker),
        recommendations_label: escape_html(t.recommendations_label),
        recommendations_intro: escape_html(t.recommendations_intro),
        recommendation_no_data: escape_html(t.recommendation_no_data),
        recommendation_mixed_protocols: escape_html(t.recommendation_mixed_protocols),
        recommendation_wslink_enable: escape_html(t.recommendation_wslink_enable),
        recommendation_pws_disable: escape_html(t.recommendation_pws_disable),
        recommendation_ssl_proxy: escape_html(t.recommendation_ssl_proxy),
        recommendation_plain_http: escape_html(t.recommendation_plain_http),
        recommendation_path_copy: escape_html(t.recommendation_path_copy),
        docs_title: escape_html(docs_title),
        docs_summary: escape_html(docs_summary),
        docs_body: render_markdown(readme_for_lang(lang)),
        code_label: escape_html(t.code_label),
        expires_label: escape_html(t.expires_label),
        request_count_label: escape_html(t.request_count_label),
        last_seen_label: escape_html(t.last_seen_label),
        loading: escape_html(t.loading),
        unknown: escape_html(t.unknown),
        time_label: escape_html(t.time_label),
        method_label: escape_html(t.method_label),
        path_label: escape_html(t.path_label),
        detection_label: escape_html(t.detection_label),
        forwarded_proto_label: escape_html(t.forwarded_proto_label),
        port_label: escape_html(t.port_label),
        remote_addr_label: escape_html(t.remote_addr_label),
        content_type_label: escape_html(t.content_type_label),
        host_label: escape_html(t.host_label),
        body_bytes_label: escape_html(t.body_bytes_label),
        query_string_label: escape_html(t.query_string_label),
        parsed_fields_label: escape_html(t.parsed_fields_label),
        raw_body_label: escape_html(t.raw_body_label),
        relevant_headers_label: escape_html(t.relevant_headers_label),
        no_parsed_fields: escape_html(t.no_parsed_fields),
        empty_body: escape_html(t.empty_body),
        no_query_string: escape_html(t.no_query_string),
        no_headers: escape_html(t.no_headers),
        home_link_label: escape_html(t.home_link_label),
        copy_label: escape_html(t.copy_label),
        copied_label: escape_html(t.copied_label),
        send_test_request_label: escape_html(t.send_test_request_label),
        test_request_sending_label: escape_html(t.test_request_sending_label),
        test_request_sent_label: escape_html(t.test_request_sent_label),
        test_request_failed_label: escape_html(t.test_request_failed_label),
        waiting_for_data_label: escape_html(t.waiting_for_data_label),
        session_expired_banner: escape_html(t.session_expired_banner),
        offline_label: escape_html(t.offline_label),
        detected_label: escape_html(t.detected_label),
        recommendations_actions_label: escape_html(t.recommendations_actions_label),
        chip_protocol_wslink: escape_html(t.chip_protocol_wslink),
        chip_protocol_pws: escape_html(t.chip_protocol_pws),
        chip_protocol_mixed: escape_html(t.chip_protocol_mixed),
        chip_route_ssl: escape_html(t.chip_route_ssl),
        chip_route_plain: escape_html(t.chip_route_plain),
        event_number_prefix: escape_html(t.event_number_prefix),
        code,
        hostname,
        api_path,
    };

    template.render().unwrap()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn readme_for_lang(lang: UiLang) -> &'static str {
    match lang {
        UiLang::Cs => README_CS,
        UiLang::En => README_EN,
    }
}

fn render_markdown(markdown: &str) -> String {
    let parser = Parser::new_ext(
        markdown,
        Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES,
    );
    let mut html_output = String::new();
    html::push_html(&mut html_output, parser);
    html_output
}
