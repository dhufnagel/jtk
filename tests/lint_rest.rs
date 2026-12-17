//! The rules of group R: REST resources (Jakarta REST, Quarkus REST).

mod common;
use common::{fixed, fixed_with_options, lines_of, messages, violations, violations_with_options};

#[test]
fn redundant_path_param_constraint() {
    let source = r#"import jakarta.validation.constraints.NotNull;
import org.jboss.resteasy.reactive.RestPath;

class ItemResource {
    Item get(@RestPath @NotNull UUID id) { return null; }

    Item byName(@NotNull String name) { return null; }
}
"#;
    assert_eq!(lines_of("R001", source), [5]);
    assert_eq!(messages("R001", source), ["Path parameter is never null: @NotNull is redundant"]);
}

#[test]
fn redundant_path_param_constraint_fix() {
    let source = r#"import jakarta.validation.constraints.NotEmpty;
import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.Path;
import org.jboss.resteasy.reactive.RestPath;

@Path("/items/{id}")
class ItemResource {
    Item get(@RestPath @NotNull /* id */ UUID id) { return null; }

    Item put(@RestPath @NotNull(message = "id") @NotEmpty
            String id, @NotNull Item item) { return null; }
}
"#;
    let expected = r#"import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.Path;
import org.jboss.resteasy.reactive.RestPath;

@Path("/items/{id}")
class ItemResource {
    Item get(@RestPath /* id */ UUID id) { return null; }

    Item put(@RestPath String id, @NotNull Item item) { return null; }
}
"#;
    assert_eq!(fixed("R001", source), expected);
    assert_eq!(fixed("R001", expected), expected);
}

#[test]
fn redundant_path_param_constraint_fix_removes_unused_import() {
    let source = r#"import javax.validation.constraints.NotNull;
import javax.validation.constraints.*;
import javax.ws.rs.PathParam;

class ItemResource {
    Item put(@PathParam("id") @NotNull Long id, @PathParam("version") @javax.validation.constraints.NotNull int v) {
        return null;
    }
}
"#;
    let expected = r#"import javax.validation.constraints.*;
import javax.ws.rs.PathParam;

class ItemResource {
    Item put(@PathParam("id") Long id, @PathParam("version") int v) {
        return null;
    }
}
"#;
    assert_eq!(fixed("R001", source), expected);
}

#[test]
fn redundant_path_param_constraint_fix_keeps_import_used_elsewhere() {
    let used_twice = r#"import javax.validation.constraints.NotNull;
import javax.ws.rs.PathParam;

class ItemResource {
    Item get(@PathParam("id") @NotNull Long id) { return null; }

    Item put(@PathParam("id") @NotNull Long id) { return null; } // jtk:ignore[R001]
}
"#;
    let expected = r#"import javax.validation.constraints.NotNull;
import javax.ws.rs.PathParam;

class ItemResource {
    Item get(@PathParam("id") Long id) { return null; }

    Item put(@PathParam("id") @NotNull Long id) { return null; } // jtk:ignore[R001]
}
"#;
    assert_eq!(fixed("R001", used_twice), expected);
    let used_in_javadoc = r#"import javax.validation.constraints.NotNull;
import javax.ws.rs.PathParam;

/** Validates with {@link NotNull}. */
class ItemResource {
    Item get(@PathParam("id") @NotNull Long id) { return null; }
}
"#;
    assert_eq!(fixed("R001", used_in_javadoc), used_in_javadoc.replace("@NotNull Long", "Long"));
}

#[test]
fn redundant_path_param_constraint_annotations() {
    let source = r#"import javax.validation.constraints.NotNull;
import javax.ws.rs.PathParam;

class ItemResource {
    Item get(@PathParam("id") @NotNull(message = "id", groups = Strict.class) Long id) { return null; }

    Item qualified(@jakarta.ws.rs.PathParam("id") final @jakarta.validation.constraints.NotNull Long id) {
        return null;
    }

    Item query(@QueryParam("id") @NotNull Long id) { return null; }
}
"#;
    assert_eq!(lines_of("R001", source), [5, 7]);
}

#[test]
fn redundant_path_param_constraint_other_not_null() {
    let source = r#"import lombok.NonNull;
import org.jboss.resteasy.reactive.RestPath;
import com.example.NotNull;

class ItemResource {
    Item get(@RestPath @NotNull @NonNull Long id) { return null; }
}
"#;
    assert!(lines_of("R001", source).is_empty());
}

#[test]
fn redundant_path_param_constraint_not_empty() {
    let source = r#"import jakarta.validation.constraints.NotBlank;
import jakarta.validation.constraints.NotEmpty;
import jakarta.ws.rs.Path;
import jakarta.ws.rs.PathParam;
import org.jboss.resteasy.reactive.RestPath;

@Path("/shops/{shop}/items")
class ItemResource {
    @Path("{id}")
    Item get(@RestPath @NotEmpty String id, @PathParam("shop") @NotEmpty String shop) { return null; }

    @Path(value = "{ id : [0-9]{3} }/{name}")
    Item regex(@RestPath @NotEmpty String id, @RestPath("name") @NotEmpty String other) { return null; }

    @Path(Paths.BY_ID)
    Item constant(@RestPath @NotEmpty String id) { return null; }

    Item subResource(@PathParam("id") @NotEmpty String id) { return null; }

    @Path("{id}")
    Item blank(@RestPath @NotBlank String id) { return null; }

    @Path("{" + "id}")
    Item concatenated(@RestPath("") @NotEmpty String id, @PathParam("") @NotEmpty String other) { return null; }
}
"#;
    assert_eq!(lines_of("R001", source), [10, 10, 13, 24]);
    assert_eq!(messages("R001", source), ["Path parameter is never empty: @NotEmpty is redundant"; 4]);
}

#[test]
fn redundant_path_param_constraint_rest_client() {
    let source = r#"import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.PathParam;
import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;

@RegisterRestClient(configKey = "items")
interface ItemClient {
    Item get(@PathParam("id") @NotNull Long id);
}
"#;
    assert!(lines_of("R001", source).is_empty());
}

#[test]
fn path_segment_name() {
    let source = r#"import jakarta.ws.rs.GET;
import jakarta.ws.rs.Path;

@Path("/serviceItems/{itemId}")
class ItemResource {
    @GET
    @Path("/service-items/{itemId}/sub_items")
    Item get() { return null; }
}
"#;
    assert_eq!(violations("R003", source), ["4:9 R003", "7:36 R003"]);
    assert_eq!(
        messages("R003", source),
        [
            "Path segment 'serviceItems' does not match the pattern '[a-z0-9]+(-[a-z0-9]+)*'",
            "Path segment 'sub_items' does not match the pattern '[a-z0-9]+(-[a-z0-9]+)*'"
        ]
    );
}

#[test]
fn path_segment_name_templates_and_values() {
    let source = r#"import javax.ws.rs.Path;

@Path("//items//v2/")
interface ItemResource {
    @Path("{id: [A-Z]{3}/[a-z]+}/v{version}/items.{format}/{Name}")
    Item get();

    @Path(Paths.ITEMS_BY_ID)
    Item constant();

    @Path("/items/" + "byName")
    Item concatenated();

    @Path(value = "/items\t/Big")
    Item escaped();

    @Path("")
    Item empty();

    @jakarta.ws.rs.Path("/Items")
    Item qualified();

    @com.example.Path("/Items")
    Item other();

    @Path("{id: \\d+}/Big")
    Item regex();

    @Path("/a}/BadName")
    Item stray();

    @Path("""
            /Text""")
    Item textBlock();
}
"#;
    let pattern = "does not match the pattern '[a-z0-9]+(-[a-z0-9]+)*'";
    assert_eq!(
        violations_with_options("R003", "", source),
        [
            format!("11:11 R003 Path segment 'byName' {pattern}"),
            format!("20:27 R003 Path segment 'Items' {pattern}"),
            format!("26:11 R003 Path segment 'Big' {pattern}"),
            format!("29:13 R003 Path segment 'a}}' {pattern}"),
            format!("29:16 R003 Path segment 'BadName' {pattern}"),
            format!("32:11 R003 Path segment 'Text' {pattern}"),
        ]
    );
}

#[test]
fn path_segment_name_ignored_types() {
    let source = r#"import jakarta.ws.rs.Path;
import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;

@RegisterRestClient
@Path("/serviceItems")
interface ItemClient {
    @Path("/byName")
    Item get();

    interface Nested {
        @Path("/byName")
        Item get();
    }
}
"#;
    assert!(lines_of("R003", source).is_empty());
    let options = "[R003]\nignore-annotated = [\"com.example.External\"]\n";
    assert_eq!(
        violations_with_options("R003", options, source),
        [
            "5:9 R003 Path segment 'serviceItems' does not match the pattern '[a-z0-9]+(-[a-z0-9]+)*'",
            "7:13 R003 Path segment 'byName' does not match the pattern '[a-z0-9]+(-[a-z0-9]+)*'",
            "11:17 R003 Path segment 'byName' does not match the pattern '[a-z0-9]+(-[a-z0-9]+)*'",
        ]
    );
    let source = r#"import jakarta.ws.rs.Path;

@com.example.External
@Path("/serviceItems")
class ItemResource {
    @Path("/byName")
    Item get() { return null; }
}
"#;
    assert!(violations_with_options("R003", options, source).is_empty());
}

#[test]
fn query_param_name() {
    let source = r#"import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    List<Item> list(@RestQuery("page_size") int pageSize, @RestQuery("pageSize") int size) { return null; }
}
"#;
    assert_eq!(
        violations_with_options("R002", "", source),
        ["4:32 R002 Query parameter name 'page_size' does not match the pattern '[a-z][a-zA-Z0-9]*'"]
    );
}

#[test]
fn query_param_name_annotations() {
    let source = r#"import javax.ws.rs.QueryParam;
import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    ItemResource(@QueryParam("Sort") String sort) {}

    List<Item> list(
            @QueryParam(value = "page-size") int a,
            @jakarta.ws.rs.QueryParam("page_" + "number") final int b,
            @QueryParam(Names.PAGE) int c,
            @RestQuery int page_size,
            @RestQuery("") int other_name,
            @RestQuery("pageSize") int d,
            @PathParam("item_id") String id,
            @com.example.QueryParam("x_y") int e) {
        return null;
    }
}
"#;
    assert_eq!(lines_of("R002", source), [5, 8, 9]);
}

#[test]
fn query_param_name_rest_client() {
    let source = r#"import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;
import org.jboss.resteasy.reactive.RestQuery;

@RegisterRestClient(configKey = "items")
interface ItemClient {
    List<Item> list(@RestQuery("page_size") int pageSize);

    interface Nested {
        List<Item> list(@RestQuery("page_size") int pageSize);
    }
}
"#;
    assert!(lines_of("R002", source).is_empty());
    let message = "R002 Query parameter name 'page_size' does not match the pattern '[a-z][a-zA-Z0-9]*'";
    assert_eq!(
        violations_with_options("R002", "R002 = { ignore-annotated = [] }", source),
        [format!("6:32 {message}"), format!("9:36 {message}")]
    );
}

#[test]
fn query_param_name_options() {
    let source = r#"import org.jboss.resteasy.reactive.RestQuery;
import com.example.External;

class ItemResource {
    List<Item> list(@RestQuery("page_size") int a, @RestQuery("pageSize") int b) { return null; }
}

@External
class ExternalResource {
    List<Item> list(@RestQuery("pageSize") int b) { return null; }
}
"#;
    let options = r#"R002 = { pattern = "[a-z]+(_[a-z]+)*", ignore-annotated = ["com.example.External"] }"#;
    assert_eq!(
        violations_with_options("R002", options, source),
        ["5:63 R002 Query parameter name 'pageSize' does not match the pattern '[a-z]+(_[a-z]+)*'"]
    );
}

#[test]
fn query_param_name_bean_params() {
    let source = r#"import jakarta.ws.rs.QueryParam;
import org.jboss.resteasy.reactive.RestQuery;

class Paging {
    @QueryParam("page_size")
    int pageSize;

    @RestQuery
    int page_number;

    @RestQuery("sort_by") String sortBy, order;
}

record Filter(@RestQuery("min_price") int minPrice, @RestQuery("maxPrice") int maxPrice) {}
"#;
    assert_eq!(lines_of("R002", source), [5, 11, 14]);
}

#[test]
fn query_param_name_setters_and_text_blocks() {
    let source = r#"import jakarta.ws.rs.QueryParam;
import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    @QueryParam("page_size")
    void setPageSize(int pageSize) {}

    List<Item> list(@RestQuery("""
            text_block""") int a, @RestQuery("page\nSize") int b, @RestQuery("""
            pageSize""") int c,
            @RestQuery("""
            page_size
            """) int d) { return null; }
}
"#;
    let pattern = "does not match the pattern '[a-z][a-zA-Z0-9]*'";
    assert_eq!(
        violations_with_options("R002", "", source),
        [
            format!("5:17 R002 Query parameter name 'page_size' {pattern}"),
            format!("8:32 R002 Query parameter name 'text_block' {pattern}"),
            format!("11:24 R002 Query parameter name 'page_size\\n' {pattern}"),
        ]
    );
}

#[test]
fn redundant_path_param_constraint_nested_resource() {
    let source = r#"import jakarta.validation.constraints.NotEmpty;
import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.GET;
import jakarta.ws.rs.Path;
import jakarta.ws.rs.PathParam;

@Path("/a/{id}")
class Outer {
    @Path("/b")
    static class Inner {
        @GET
        Item get(@PathParam("id") @NotEmpty @NotNull String id) { return null; }
    }

    static class SubResource {
        @GET
        Item get(@PathParam("id") @NotEmpty @NotNull String id) { return null; }
    }
}
"#;
    assert_eq!(violations("R001", source), ["17:45 R001"]);
}

#[test]
fn redundant_path_param_constraint_undeclared_template() {
    let source = r#"import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.Path;
import jakarta.ws.rs.PathParam;

@Path("/items/{id}")
class ItemResource {
    @Path("{version}")
    Item get(@PathParam("id") @NotNull String id, @PathParam("version") @NotNull String v) { return null; }

    Item undeclared(@PathParam("name") @NotNull String name) { return null; }

    @Path(Paths.BY_NAME)
    Item constant(@PathParam("name") @NotNull String name) { return null; }

    Item unknownName(@PathParam(Names.NAME) @NotNull String name) { return null; }
}
"#;
    assert_eq!(lines_of("R001", source), [8, 8, 13, 15]);
}

#[test]
fn redundant_path_param_constraint_inherited_path() {
    let source = r#"import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.Path;
import org.jboss.resteasy.reactive.RestPath;

@Path("/items")
class ItemResource implements ItemApi {
    public Item get(@RestPath @NotNull String id) { return null; }

    @Path("/all")
    public Item all(@RestPath @NotNull String id) { return null; }
}
"#;
    assert_eq!(lines_of("R001", source), [7]);
}

#[test]
fn jax_rs_param_annotation() {
    let source = r#"import jakarta.ws.rs.QueryParam;
import org.jboss.resteasy.reactive.RestPath;

class ItemResource {
    Item get(@RestPath String id, @QueryParam("page") int page) { return null; }
}
"#;
    assert_eq!(violations("R004", source), ["5:35 R004"]);
    assert_eq!(messages("R004", source), ["Use @RestQuery instead of @QueryParam"]);
}

#[test]
fn jax_rs_param_annotation_elements() {
    let source = r#"import jakarta.ws.rs.*;
import org.jboss.resteasy.reactive.RestResponse;

class ItemResource {
    @HeaderParam("X-Tenant") String tenant;

    ItemResource(@javax.ws.rs.CookieParam("session") String session) {}

    Item get(@PathParam("id") String id, @FormParam("name") String name, @MatrixParam("v") int v) { return null; }

    @QueryParam("sort")
    void setSort(String sort) {}

    record Filter(@QueryParam("q") String q) {}
}
"#;
    assert_eq!(lines_of("R004", source), [5, 7, 9, 9, 9, 14]);
    assert_eq!(
        messages("R004", source),
        [
            "Use @RestHeader instead of @HeaderParam",
            "Use @RestCookie instead of @CookieParam",
            "Use @RestPath instead of @PathParam",
            "Use @RestForm instead of @FormParam",
            "Use @RestMatrix instead of @MatrixParam",
            "Use @RestQuery instead of @QueryParam",
        ]
    );
}

#[test]
fn jax_rs_param_annotation_only_with_quarkus_rest() {
    let source = r#"import jakarta.ws.rs.QueryParam;

class ItemResource {
    Item get(@QueryParam("page") int page) { return null; }
}
"#;
    assert!(lines_of("R004", source).is_empty());
    let options = "R004 = { quarkus-rest = true }";
    assert_eq!(violations_with_options("R004", options, source), ["4:14 R004 Use @RestQuery instead of @QueryParam"]);
    let on_demand = format!("import org.jboss.resteasy.reactive.*;\n{source}");
    assert_eq!(lines_of("R004", &on_demand), [5]);
    let static_import = format!("import static org.jboss.resteasy.reactive.RestResponse.ok;\n{source}");
    assert_eq!(lines_of("R004", &static_import), [5]);
}

#[test]
fn jax_rs_param_annotation_rest_client() {
    let source = r#"import jakarta.ws.rs.QueryParam;
import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;
import org.jboss.resteasy.reactive.RestQuery;

@RegisterRestClient
interface ItemClient {
    List<Item> list(@QueryParam("page") int page);

    class Nested {
        @QueryParam("q") String q;
    }
}
"#;
    assert!(lines_of("R004", source).is_empty());
    assert_eq!(violations_with_options("R004", "R004 = { ignore-annotated = [] }", source).len(), 2);
}

#[test]
fn jax_rs_param_annotation_fix() {
    let source = r#"import jakarta.ws.rs.GET;
import jakarta.ws.rs.QueryParam;
import org.jboss.resteasy.reactive.RestPath;

class ItemResource {
    @GET
    List<Item> list(@RestPath String id, @QueryParam("page") int page) { return null; }
}
"#;
    let expected = r#"import jakarta.ws.rs.GET;
import org.jboss.resteasy.reactive.RestPath;
import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    @GET
    List<Item> list(@RestPath String id, @RestQuery int page) { return null; }
}
"#;
    assert_eq!(fixed("R004", source), expected);
    assert_eq!(fixed("R004", expected), expected);
}

#[test]
fn jax_rs_param_annotation_fix_keeps_names() {
    let source = r#"import jakarta.ws.rs.*;
import org.jboss.resteasy.reactive.RestForm;
import org.jboss.resteasy.reactive.RestHeader;
import org.jboss.resteasy.reactive.RestPath;
import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    @HeaderParam("X-Request-ID") String xRequestId;
    @HeaderParam("authorization") String authorization;
    @HeaderParam("tenant") String tenantId;
    @HeaderParam("X-URL") String xURL;
    @HeaderParam("Request_id") String request_id;
    @QueryParam("q") String q, query;

    List<Item> list(@QueryParam("page_size") int pageSize, @QueryParam(value = "page") int page,
            @QueryParam(Names.SORT) String sort, @QueryParam(/* the id */ "id") String id,
            @PathParam("") String empty, @javax.ws.rs.FormParam("name") String name) { return null; }

    record Filter(@QueryParam("text") String text) {}
}
"#;
    let expected = r#"import jakarta.ws.rs.*;
import org.jboss.resteasy.reactive.RestForm;
import org.jboss.resteasy.reactive.RestHeader;
import org.jboss.resteasy.reactive.RestPath;
import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    @RestHeader String xRequestId;
    @RestHeader String authorization;
    @RestHeader("tenant") String tenantId;
    @RestHeader("X-URL") String xURL;
    @RestHeader("Request_id") String request_id;
    @RestQuery("q") String q, query;

    List<Item> list(@RestQuery("page_size") int pageSize, @RestQuery int page,
            @RestQuery(Names.SORT) String sort, @RestQuery(/* the id */ "id") String id,
            @PathParam("") String empty, @RestForm String name) { return null; }

    record Filter(@RestQuery String text) {}
}
"#;
    assert_eq!(fixed("R004", source), expected);
    assert_eq!(lines_of("R004", expected), [17]);
}

#[test]
fn jax_rs_param_annotation_fix_imports() {
    let source = r#"import jakarta.ws.rs.QueryParam;

class ItemResource {
    List<Item> list(@QueryParam("page") int page, @QueryParam("size") int size) { return null; }
}
"#;
    let expected = r#"import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    List<Item> list(@RestQuery int page, @RestQuery int size) { return null; }
}
"#;
    assert_eq!(fixed_with_options("R004", "R004 = { quarkus-rest = true }", source), expected);

    let clash = r#"import com.example.RestQuery;
import jakarta.ws.rs.QueryParam;
import org.jboss.resteasy.reactive.RestPath;

class ItemResource {
    List<Item> list(@QueryParam("page") int page) { return RestQuery.all(); }
}
"#;
    let expected = r#"import com.example.RestQuery;
import org.jboss.resteasy.reactive.RestPath;

class ItemResource {
    List<Item> list(@org.jboss.resteasy.reactive.RestQuery int page) { return RestQuery.all(); }
}
"#;
    assert_eq!(fixed("R004", clash), expected);
}

#[test]
fn implicitly_nullable() {
    let source = r#"import jakarta.validation.constraints.NotNull;
import jakarta.ws.rs.QueryParam;
import java.util.Optional;
import org.jboss.resteasy.reactive.RestQuery;

class ItemResource {
    List<Item> list(@RestQuery String filter, @RestQuery Optional<String> sort, @RestQuery @NotNull String tag) {
        return null;
    }

    List<Item> search(@QueryParam("q") String query, String other) { return null; }
}
"#;
    assert_eq!(violations("R005", source), ["7:39 R005", "11:47 R005"]);
    assert_eq!(
        messages("R005", source),
        [
            "Query parameter 'filter' may be null: declare it @NotNull or Optional",
            "Query parameter 'query' may be null: declare it @NotNull or Optional",
        ]
    );
}

#[test]
fn implicitly_nullable_exemptions() {
    let source = r#"import jakarta.annotation.Nullable;
import jakarta.validation.constraints.NotBlank;
import jakarta.validation.constraints.NotEmpty;
import java.util.*;
import javax.ws.rs.DefaultValue;
import javax.ws.rs.QueryParam;

class ItemResource {
    List<Item> list(
            @QueryParam("page") int page,
            @QueryParam("size") @DefaultValue("20") Integer size,
            @QueryParam("from") OptionalInt from,
            @QueryParam("to") java.util.OptionalLong to,
            @QueryParam("q") @NotBlank String query,
            @QueryParam("t") @NotEmpty String tag,
            @QueryParam("c") @javax.validation.constraints.NotNull String category,
            @QueryParam("ids") List<UUID> ids,
            @QueryParam("states") Set<String> states,
            @QueryParam("sorted") SortedSet<String> sorted,
            @QueryParam("names") String[] names,
            @QueryParam("n") @Nullable String note,
            @QueryParam("limit") Long limit,
            @QueryParam("all") Collection<String> all,
            @QueryParam("k") java.lang.@NotBlank String key,
            @QueryParam("v") String @Size(max = 3) [] values,
            @QueryParam("j") @org.jetbrains.annotations.NotNull String checked) {
        return null;
    }
}
"#;
    assert_eq!(lines_of("R005", source), [22, 23, 26]);
}

#[test]
fn implicitly_nullable_bean_params_and_clients() {
    let source = r#"import org.eclipse.microprofile.rest.client.inject.RegisterRestClient;
import org.jboss.resteasy.reactive.RestQuery;

record Filter(@RestQuery String name, @RestQuery int page, String other) {}

class Paging {
    @RestQuery Integer size;
    @RestQuery("from") String from, to;
    String cursor;

    Paging(@RestQuery String sort) {}
}

@RegisterRestClient
interface ItemClient {
    List<Item> list(@RestQuery String filter);

    record Query(@RestQuery String name) {}
}
"#;
    assert_eq!(violations("R005", source), ["4:33 R005", "7:24 R005", "8:31 R005", "8:37 R005", "11:30 R005"]);
}

#[test]
fn implicitly_nullable_record_packages() {
    let source = r#"package com.acme.items.api;

import jakarta.validation.constraints.NotNull;
import java.util.*;
import org.jboss.resteasy.reactive.RestQuery;

public record ItemRequest(String name, int count, Optional<String> note, @NotNull UUID id, List<String> tags,
        @RestQuery List<String> q) {

    record Line(Long amount) {}
}

class Holder {
    String value;
}
"#;
    assert!(violations_with_options("R005", "", source).is_empty());
    let options = r#"R005 = { record-packages = ["**.api"] }"#;
    let message = "may be null: declare it @NotNull or Optional";
    assert_eq!(
        violations_with_options("R005", options, source),
        [
            format!("7:34 R005 Record component 'name' {message}"),
            format!("7:105 R005 Record component 'tags' {message}"),
            format!("10:22 R005 Record component 'amount' {message}"),
        ]
    );
    for other in [r#"["com.acme.*"]"#, r#"["**.dto"]"#, r#"["api"]"#] {
        let options = format!("R005 = {{ record-packages = {other} }}");
        assert!(violations_with_options("R005", &options, source).is_empty(), "{other}");
    }
    let options = r#"R005 = { record-packages = ["com.acme.*.api"] }"#;
    assert_eq!(violations_with_options("R005", options, source).len(), 3);
}

#[test]
fn implicitly_nullable_package_patterns() {
    let matching = [("api", "**.api"), ("com.acme.api.v1", "**.api.**"), ("com.acme.items", "com.acme.*")];
    let not_matching = [("com.acme.api.v1", "**.api"), ("com.acme.items.api", "com.acme.*"), ("", "**")];
    for (package, pattern) in matching.into_iter().chain(not_matching) {
        let declaration = if package.is_empty() { String::new() } else { format!("package {package};\n") };
        let source = format!("{declaration}record A(String name) {{}}\n");
        let options = format!("R005 = {{ record-packages = [\"{pattern}\"] }}");
        let reported = !violations_with_options("R005", &options, &source).is_empty();
        assert_eq!(reported, matching.contains(&(package, pattern)), "{package} {pattern}");
    }
}
