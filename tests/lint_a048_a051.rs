//! A048 and A051: mutable static state, a static field that is not final or that holds a mutable collection.

mod common;
use common::{fixed, messages, unsafe_fixed, violations, violations_with_options};

#[test]
fn non_final_static_fields() {
    let source = "class A {
    static int counter;
    private static String name = \"a\", other;
    static final int MAX = 1;
    int instance;
    private static volatile A instance2;
    enum E {
        X { static int inBody; };
        static int inEnum;
    }
    interface I {
        int CONSTANT = 1;
        class C {
            public static long serialVersionUID = 1L;
        }
    }
    record R(int a) {
        static int inRecord;
    }
    Object o = new Object() {
        static int inAnonymous;
    };
    void f() {
        int local;
    }
}
";
    assert_eq!(
        violations("A048", source),
        ["2:16 A048", "3:27 A048", "3:39 A048", "8:24 A048", "9:20 A048", "14:32 A048", "18:20 A048", "21:20 A048"]
    );
    assert_eq!(
        messages("A048", source)[0],
        "Static field 'counter' should be final: keep mutable state in instances or inject it"
    );
}

#[test]
fn skips_framework_managed_fields() {
    let source = "import jakarta.inject.Inject;
import org.junit.jupiter.api.io.TempDir;
import org.mockito.Mock;
class A {
    @Inject static Service service;
    @TempDir static java.nio.file.Path dir;
    @Mock static Service mock;
    @Deprecated static int reported;
}
";
    assert_eq!(violations("A048", source), ["8:28 A048"]);
}

#[test]
fn ignore_annotated_option_replaces_the_default() {
    let source = "import jakarta.inject.Inject;
class A {
    @Inject static Service service;
    @com.acme.Managed static int managed;
}
";
    let options = "[A048]\nignore-annotated = [\"com.acme.Managed\"]";
    assert_eq!(
        violations_with_options("A048", options, source),
        ["3:28 A048 Static field 'service' should be final: keep mutable state in instances or inject it"]
    );
}

#[test]
fn skips_fields_set_up_before_all_tests() {
    let source = "import org.junit.jupiter.api.BeforeAll;
import org.junit.BeforeClass;
class ATest {
    private static Server server;
    private static Client client;
    private static int other;
    @BeforeAll
    static void start() {
        server = new Server();
        ATest.client = new Client();
    }
    @BeforeClass
    public static void setUp() {
        other++;
    }
}
";
    assert!(violations("A048", source).is_empty());
}

#[test]
fn fix_adds_final_to_private_fields_with_a_value_never_assigned() {
    let source = "class A {
    private static int a = 1;
    private static int b = 2;
    private static int c;
    private static @Nullable String d = null;
    private static int e = 1, f = 2;
    private static int g = 1, h;
    void m() {
        b = 3;
    }
    static {
        c = 1;
    }
    private static class Nested {
        static int i = 1;
    }
}
";
    let expected = "class A {
    private static final int a = 1;
    private static int b = 2;
    private static int c;
    private static final @Nullable String d = null;
    private static final int e = 1, f = 2;
    private static int g = 1, h;
    void m() {
        b = 3;
    }
    static {
        c = 1;
    }
    private static class Nested {
        static final int i = 1;
    }
}
";
    assert_eq!(fixed("A048", source), expected);
    assert_eq!(fixed("A048", expected), expected);
}

#[test]
fn fix_is_unsafe_for_fields_other_files_may_assign() {
    let source = "class A {
    static int a = 1;
    public static int b = 1;
    static int c = 1;
    void m() {
        A.c += 1;
        this.c++;
    }
}
";
    assert_eq!(fixed("A048", source), source);
    let expected = "class A {
    static final int a = 1;
    public static final int b = 1;
    static int c = 1;
    void m() {
        A.c += 1;
        this.c++;
    }
}
";
    assert_eq!(unsafe_fixed("A048", source), expected);
}

#[test]
fn fix_keeps_comments_and_annotations_on_their_lines() {
    let source = "class A {
    @SuppressWarnings(\"x\")
    private static /* shared */ Map<String, String> m = Map.of();
}
";
    let expected = "class A {
    @SuppressWarnings(\"x\")
    private static final /* shared */ Map<String, String> m = Map.of();
}
";
    assert_eq!(fixed("A048", source), expected);
}

#[test]
fn static_fields_holding_mutable_collections() {
    let source = "import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import com.google.common.collect.Lists;
class A {
    static final List<String> LIST = new ArrayList<>();
    private static final Map<String, Integer> CACHE = new ConcurrentHashMap<>();
    static Set<String> set = new HashSet<>(List.of(\"a\"));
    static final Map<String, String> BRACES = new HashMap<>() {{ put(\"a\", \"b\"); }};
    static final List<String> GUAVA = Lists.newArrayList();
    static final Set<E> ENUMS = EnumSet.of(E.X);
    static final List<String> SYNC = Collections.synchronizedList(new ArrayList<>());
    static final Deque<String> QUEUE = new java.util.ArrayDeque<>();
    static final List<String> IMMUTABLE = List.of(\"a\");
    static final List<String> FIXED = Arrays.asList(\"a\");
    static final List<String> WRAPPED = Collections.unmodifiableList(new ArrayList<>());
    static final int[] ARRAY = {1};
    final List<String> instance = new ArrayList<>();
    static final List<String> UNSET;
    interface I {
        List<String> IN_INTERFACE = new LinkedList<>();
    }
    enum E { X }
}
";
    assert_eq!(
        violations("A051", source),
        [
            "5:31 A051",
            "6:47 A051",
            "7:24 A051",
            "8:38 A051",
            "9:31 A051",
            "10:25 A051",
            "11:31 A051",
            "12:32 A051",
            "20:22 A051"
        ]
    );
    let messages = messages("A051", source);
    assert_eq!(
        messages[0],
        "Static field 'LIST' holds a mutable list: make it unmodifiable (Collections.unmodifiableList, or List.of \
         from Java 9) or keep the state in an instance"
    );
    assert_eq!(
        messages[1],
        "Static field 'CACHE' holds a mutable map: make it unmodifiable (Collections.unmodifiableMap, or Map.of \
         from Java 9) or keep the state in an instance"
    );
    assert_eq!(messages[7], "Static field 'QUEUE' holds a mutable queue: keep the state in an instance");
}

#[test]
fn collection_classes_of_other_packages_do_not_count() {
    let source = "import com.acme.ArrayList;
class A {
    static final java.util.List<String> LIST = new ArrayList<>();
    static final Object MAP = new com.acme.HashMap();
}
";
    assert!(violations("A051", source).is_empty());
}

#[test]
fn compact_source_files() {
    let source = "import java.util.*;

static int count = 0;
static final List<String> NAMES = new ArrayList<>();

void main() {
    System.out.println(count);
}
";
    assert_eq!(violations("A048,A051", source), ["3:12 A048", "4:27 A051"]);
    assert!(fixed("A048", source).contains("static final int count = 0;"));
}

#[test]
fn fields_of_enum_constant_bodies_get_an_unsafe_fix() {
    let source = "enum E {
    A { static int z = 1; };
}
";
    assert_eq!(fixed("A048", source), source);
    assert!(unsafe_fixed("A048", source).contains("static final int z = 1;"));
}

#[test]
fn mutable_collections_through_static_imports() {
    let source = "import static java.util.Collections.synchronizedList;
import static com.google.common.collect.Maps.*;
import static java.util.Collections.emptyList;
import static com.acme.Lists.newArrayList;
class A {
    static final List<String> SYNC = synchronizedList(new ArrayList<>());
    static final Map<String, String> MAP = newHashMap();
    static final List<String> EMPTY = emptyList();
    static final List<String> OTHER = newArrayList();
}
";
    assert_eq!(violations("A051", source), ["6:31 A051", "7:38 A051"]);
}
