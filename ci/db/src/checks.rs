//! What a test asks of every form in the same words, through every driver.

/// The functions that ask it, for the module of a client: they stand on its `connect`, `insert`,
/// `one`, `all` and `refusal`.
macro_rules! checks {
  () => {
    /// A session whose tables `t`, `o` and `b` have the columns that `column` declares, with
    /// every value in the form `T`.
    pub fn session<T: Storable>(column: impl Fn(&str) -> String) -> Client {
      let mut client = connect();
      client
        .batch_execute(&crate::tables(column))
        .expect("the tables");
      for value in crate::VALUES {
        insert(&mut client, "t", &T::of(value)).expect("a row of t");
      }
      for (price, qty) in crate::ORDERS {
        let row: Parameters<'_> = &[&T::of(price), &T::of(qty)];
        client
          .execute("INSERT INTO o VALUES (?, ?)", row)
          .expect("a row of o");
      }
      client
    }

    /// Asserts that a value written into a column that `column` declares comes back.
    #[track_caller]
    pub fn assert_comes_back<T>(client: &mut Client, column: &str, value: T)
    where
      T: Bind + Read + PartialEq,
    {
      let table = format!("DROP TABLE IF EXISTS x; CREATE TEMPORARY TABLE x (a {column})");
      client.batch_execute(&table).unwrap();
      insert(client, "x", &value).unwrap();
      assert_eq!(
        one::<T>(client, "SELECT a FROM x", &[]).unwrap(),
        value,
        "{column}"
      );
    }

    /// Asserts that a value is found by `=`, and that `<` and `ORDER BY` follow the numbers, and
    /// then the same with an index `i`, which a statement names that has `indexed` in place of
    /// `FROM t`.
    #[track_caller]
    pub fn assert_finds_and_sorts<T: Storable>(client: &mut Client, indexed: &str) {
      for table in ["FROM t", indexed] {
        let equal = crate::ask::EQUAL.replace("FROM t", table);
        assert_eq!(one::<i64>(client, &equal, &[&T::of("10")]).unwrap(), 1);
        let above = crate::ask::ABOVE.replace("FROM t", table);
        let above: Vec<T> = all(client, &above, &[&T::of("9")]).unwrap();
        assert_eq!(crate::texts(&above), ["10", "100"]);
        let order = crate::ask::ORDER.replace("FROM t", table);
        assert_eq!(
          crate::texts(&all::<T>(client, &order, &[]).unwrap()),
          crate::ASCENDING
        );
        let between = format!("SELECT count(*) {table} WHERE a BETWEEN ? AND ?");
        let ends: Parameters<'_> = &[&T::of("0"), &T::of("10")];
        assert_eq!(one::<i64>(client, &between, ends).unwrap(), 3);
        if table != indexed {
          client.batch_execute("CREATE INDEX i ON t (a)").unwrap();
        }
      }
    }

    /// Asserts that equal values are one value for the server, and different ones two. The error
    /// for a value that is there already has the code `duplicate`.
    #[track_caller]
    pub fn assert_tells_apart<T: Storable>(client: &mut Client, duplicate: &str) {
      insert(client, "t", &T::of("2.50")).unwrap();
      let two: Parameters<'_> = &[&T::of("2.5"), &T::of("9")];
      let questions: [(&str, Parameters<'_>, i64); 6] = [
        ("SELECT count(a) FROM t", &[], 6),
        ("SELECT count(DISTINCT a) FROM t", &[], 5),
        (
          "SELECT count(*) FROM (SELECT a FROM t GROUP BY a) AS g",
          &[],
          5,
        ),
        ("SELECT count(*) FROM t WHERE a IN (?, ?)", two, 3),
        ("SELECT count(*) FROM t WHERE a <> ?", &two[..1], 4),
        ("SELECT count(*) FROM t JOIN o ON t.a = o.price", &[], 2),
      ];
      for (sql, parameters, count) in questions {
        assert_eq!(one::<i64>(client, sql, parameters).unwrap(), count, "{sql}");
      }
      let unique = client.batch_execute("CREATE UNIQUE INDEX u ON t (a)");
      assert_eq!(refusal(unique), duplicate);
    }
  };
}
