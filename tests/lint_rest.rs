//! The rules of group R: REST resources (Jakarta REST, Quarkus REST).

mod common;
use common::{fixed, lines_of, messages};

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
    assert!(fixed("R001", used_in_javadoc).starts_with("import javax.validation.constraints.NotNull;"));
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
    assert_eq!(messages("R001", source)[0], "Path parameter is never empty: @NotEmpty is redundant");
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
