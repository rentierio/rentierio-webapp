//! Person persistence.
//!
//! Every person row belongs to exactly one workspace. Every function here
//! takes `workspace_id` explicitly and constrains every query on it — see
//! `.agents/architecture.md`'s workspace-isolation rule. There is no
//! function here that loads, updates, or archives a person using only its
//! `id`.
//!
//! `insert` is `pub(crate)` and generic over `PgExecutor` so it can run
//! either standalone (via [`create`]) or inside
//! `rental_contracts::create_with_parties`'s own transaction, when a
//! contract-creation request inlines brand-new people.

use chrono::{DateTime, NaiveDate, Utc};
use domain::person::ValidatedPerson;
use sqlx::FromRow;
use uuid::Uuid;

use crate::PgPool;

#[derive(Debug, Clone, FromRow)]
pub struct Person {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub street: Option<String>,
    pub house_number: Option<String>,
    pub address_line_2: Option<String>,
    pub city: Option<String>,
    pub postal_code: Option<String>,
    pub country_code: Option<String>,
    pub note: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const PERSON_COLUMNS: &str = "id, workspace_id, first_name, last_name, email, phone, \
     date_of_birth, street, house_number, address_line_2, city, postal_code, country_code, \
     note, status, created_at, updated_at";

/// Which people [`list_for_workspace`] should return. `Active` is the
/// default the API applies when a caller doesn't specify a filter — see
/// CLAUDE.md's "archived people are excluded from the default new-contract
/// selector" rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonStatusFilter {
    Active,
    Archived,
    All,
}

pub(crate) async fn insert<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    workspace_id: Uuid,
    person: &ValidatedPerson,
) -> Result<Person, sqlx::Error> {
    let address = person.address.as_ref();
    sqlx::query_as::<_, Person>(&format!(
        "INSERT INTO persons
             (workspace_id, first_name, last_name, email, phone, date_of_birth,
              street, house_number, address_line_2, city, postal_code, country_code, note)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING {PERSON_COLUMNS}"
    ))
    .bind(workspace_id)
    .bind(&person.first_name)
    .bind(&person.last_name)
    .bind(&person.email)
    .bind(&person.phone)
    .bind(person.date_of_birth)
    .bind(address.map(|a| a.street.as_str()))
    .bind(address.map(|a| a.house_number.as_str()))
    .bind(address.and_then(|a| a.address_line_2.as_deref()))
    .bind(address.map(|a| a.city.as_str()))
    .bind(address.map(|a| a.postal_code.as_str()))
    .bind(address.map(|a| a.country_code.as_str()))
    .bind(&person.note)
    .fetch_one(executor)
    .await
}

/// Create a single standalone person.
pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    person: &ValidatedPerson,
) -> Result<Person, sqlx::Error> {
    insert(pool, workspace_id, person).await
}

pub async fn find_by_id_and_workspace(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Person>, sqlx::Error> {
    sqlx::query_as::<_, Person>(&format!(
        "SELECT {PERSON_COLUMNS} FROM persons WHERE id = $1 AND workspace_id = $2"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

/// People for a workspace, ordered by last name then first name — active
/// people by default; see [`PersonStatusFilter`].
pub async fn list_for_workspace(
    pool: &PgPool,
    workspace_id: Uuid,
    filter: PersonStatusFilter,
) -> Result<Vec<Person>, sqlx::Error> {
    let status_clause = match filter {
        PersonStatusFilter::All => "",
        PersonStatusFilter::Active => "AND status = 'active'",
        PersonStatusFilter::Archived => "AND status = 'archived'",
    };
    sqlx::query_as::<_, Person>(&format!(
        "SELECT {PERSON_COLUMNS} FROM persons
         WHERE workspace_id = $1 {status_clause}
         ORDER BY last_name, first_name"
    ))
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

/// Replaces a person's own editable fields (contact, address, note) —
/// never `workspace_id`, `id`, or timestamps. Consistent with
/// `properties`/`units`, an archived person is read-only history: this
/// returns `Ok(None)` both when the person does not exist in this
/// workspace and when it is archived.
pub async fn update(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    person: &ValidatedPerson,
) -> Result<Option<Person>, sqlx::Error> {
    let address = person.address.as_ref();
    sqlx::query_as::<_, Person>(&format!(
        "UPDATE persons
         SET first_name = $1, last_name = $2, email = $3, phone = $4, date_of_birth = $5,
             street = $6, house_number = $7, address_line_2 = $8, city = $9,
             postal_code = $10, country_code = $11, note = $12, updated_at = now()
         WHERE id = $13 AND workspace_id = $14 AND status = 'active'
         RETURNING {PERSON_COLUMNS}"
    ))
    .bind(&person.first_name)
    .bind(&person.last_name)
    .bind(&person.email)
    .bind(&person.phone)
    .bind(person.date_of_birth)
    .bind(address.map(|a| a.street.as_str()))
    .bind(address.map(|a| a.house_number.as_str()))
    .bind(address.and_then(|a| a.address_line_2.as_deref()))
    .bind(address.map(|a| a.city.as_str()))
    .bind(address.map(|a| a.postal_code.as_str()))
    .bind(address.map(|a| a.country_code.as_str()))
    .bind(&person.note)
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum ArchivePersonError {
    /// The person is a party on a rental contract that occupies its unit
    /// now or will in the future — archiving them would make a current or
    /// upcoming tenant's contact record read-only. See
    /// `rental_contracts::person_has_current_or_future_contract`.
    #[error("person has a current or future rental contract")]
    HasCurrentOrFutureContract,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Archive a person. Idempotent: archiving an already-archived person is a
/// successful no-op returning its current (still archived) row. Archiving
/// never removes or modifies any existing rental-contract party row —
/// history is untouched, only future selectability changes (see
/// [`PersonStatusFilter::Active`]'s use in the contract-creation
/// transaction).
///
/// The person row is locked `FOR UPDATE` for the whole check-then-archive
/// sequence, matching `units::archive`'s pairing with
/// `rental_contracts::create_with_parties`'s `FOR SHARE` lock on existing
/// persons — the two transactions serialize rather than racing.
pub async fn archive(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
) -> Result<Option<Person>, ArchivePersonError> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, Person>(&format!(
        "SELECT {PERSON_COLUMNS} FROM persons WHERE id = $1 AND workspace_id = $2 FOR UPDATE"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };

    if existing.status != "active" {
        tx.commit().await?;
        return Ok(Some(existing));
    }

    if crate::rental_contracts::person_has_current_or_future_contract(
        &mut *tx,
        existing.id,
        workspace_id,
    )
    .await?
    {
        return Err(ArchivePersonError::HasCurrentOrFutureContract);
    }

    let archived = sqlx::query_as::<_, Person>(&format!(
        "UPDATE persons SET status = 'archived', updated_at = now()
         WHERE id = $1 AND workspace_id = $2
         RETURNING {PERSON_COLUMNS}"
    ))
    .bind(id)
    .bind(workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(archived))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_pool;
    use domain::person::{validate_new_person, NewPerson};

    fn sample_person(first_name: &str) -> ValidatedPerson {
        validate_new_person(NewPerson {
            first_name: first_name.to_string(),
            last_name: "Testovaci".to_string(),
            email: Some(format!("{first_name}-{}@example.test", Uuid::new_v4())),
            phone: Some("+420 700 000 000".to_string()),
            date_of_birth: Some(NaiveDate::from_ymd_opt(1990, 1, 1).unwrap()),
            address: None,
            note: None,
        })
        .unwrap()
    }

    async fn create_workspace(pool: &PgPool) -> Uuid {
        crate::workspaces::create(pool, &format!("Ws {}", Uuid::new_v4()))
            .await
            .unwrap()
            .id
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn create_and_find_round_trip() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;

        let created = create(&pool, workspace_id, &sample_person("Jan"))
            .await
            .unwrap();
        assert_eq!(created.first_name, "Jan");
        assert_eq!(created.status, "active");

        let found = find_by_id_and_workspace(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id, created.id);
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn stores_a_complete_address() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let mut person = sample_person("Eva");
        person.address = Some(domain::person::ValidatedPersonAddress {
            street: "Hlavní".to_string(),
            house_number: "1".to_string(),
            address_line_2: None,
            city: "Brno".to_string(),
            postal_code: "60200".to_string(),
            country_code: "CZ".to_string(),
        });

        let created = create(&pool, workspace_id, &person).await.unwrap();
        assert_eq!(created.street, Some("Hlavní".to_string()));
        assert_eq!(created.country_code, Some("CZ".to_string()));
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn find_and_update_and_archive_are_isolated_by_workspace() {
        let pool = test_pool().await;
        let workspace_a = create_workspace(&pool).await;
        let workspace_b = create_workspace(&pool).await;
        let created = create(&pool, workspace_a, &sample_person("Petr"))
            .await
            .unwrap();

        assert!(find_by_id_and_workspace(&pool, created.id, workspace_b)
            .await
            .unwrap()
            .is_none());

        let mut renamed = sample_person("Renamed");
        renamed.last_name = "ByWorkspaceB".to_string();
        assert!(update(&pool, created.id, workspace_b, &renamed)
            .await
            .unwrap()
            .is_none());

        assert!(archive(&pool, created.id, workspace_b)
            .await
            .unwrap()
            .is_none());

        let still_original = find_by_id_and_workspace(&pool, created.id, workspace_a)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_original.first_name, "Petr");
        assert_eq!(still_original.status, "active");
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_is_idempotent_and_read_only_afterwards() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let created = create(&pool, workspace_id, &sample_person("Karel"))
            .await
            .unwrap();

        let first = archive(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        let second = archive(&pool, created.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.status, "archived");
        assert_eq!(second.status, "archived");

        let update_result = update(&pool, created.id, workspace_id, &sample_person("Renamed"))
            .await
            .unwrap();
        assert!(
            update_result.is_none(),
            "an archived person is read-only history and must not be editable"
        );
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn list_for_workspace_defaults_active_and_supports_archived_and_all() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let active_person = create(&pool, workspace_id, &sample_person("Aktivní"))
            .await
            .unwrap();
        let to_archive = create(&pool, workspace_id, &sample_person("Archivovaný"))
            .await
            .unwrap();
        archive(&pool, to_archive.id, workspace_id).await.unwrap();

        let active_only = list_for_workspace(&pool, workspace_id, PersonStatusFilter::Active)
            .await
            .unwrap();
        assert!(active_only.iter().any(|p| p.id == active_person.id));
        assert!(active_only.iter().all(|p| p.id != to_archive.id));

        let archived_only = list_for_workspace(&pool, workspace_id, PersonStatusFilter::Archived)
            .await
            .unwrap();
        assert!(archived_only.iter().any(|p| p.id == to_archive.id));
        assert!(archived_only.iter().all(|p| p.id != active_person.id));

        let all = list_for_workspace(&pool, workspace_id, PersonStatusFilter::All)
            .await
            .unwrap();
        assert!(all.iter().any(|p| p.id == active_person.id));
        assert!(all.iter().any(|p| p.id == to_archive.id));
    }

    async fn create_unit(pool: &PgPool, workspace_id: Uuid) -> Uuid {
        let property = domain::property::validate_new_property(domain::property::NewProperty {
            name: format!("Prop {}", Uuid::new_v4()),
            street: "Testovaci".to_string(),
            house_number: "1".to_string(),
            address_line_2: None,
            city: "Praha".to_string(),
            postal_code: "10000".to_string(),
            country_code: "CZ".to_string(),
            note: None,
        })
        .unwrap();
        let unit = domain::unit::validate_new_unit(domain::unit::NewUnit {
            name: "Byt 1".to_string(),
            unit_number: None,
            unit_type: "apartment".to_string(),
            floor_number: Some(0),
            floor_label: None,
            disposition: None,
            area_m2: None,
            note: None,
        })
        .unwrap();
        let (_property, units) =
            crate::properties::create_with_units(pool, workspace_id, &property, &[unit])
                .await
                .unwrap();
        units[0].id
    }

    #[tokio::test]
    #[ignore = "requires PostgreSQL (task dev:up); run via task test:integration"]
    async fn archive_rejects_a_person_with_a_current_or_future_contract() {
        let pool = test_pool().await;
        let workspace_id = create_workspace(&pool).await;
        let person = create(&pool, workspace_id, &sample_person("Nájemník"))
            .await
            .unwrap();
        let unit_id = create_unit(&pool, workspace_id).await;
        let contract = domain::rental_contract::validate_new_rental_contract(
            domain::rental_contract::NewRentalContract {
                unit_id,
                contract_number: None,
                starts_on: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                ends_on: None,
                monthly_rent_amount_minor: 1_450_000,
                currency_code: "CZK".to_string(),
                payment_due_day: 15,
                required_deposit_amount_minor: 2_900_000,
                note: None,
            },
        )
        .unwrap();
        crate::rental_contracts::create_with_parties(
            &pool,
            workspace_id,
            &contract,
            &[crate::rental_contracts::PartyInput {
                person: crate::rental_contracts::PartyPersonInput::Existing(person.id),
                is_primary_contact: true,
            }],
        )
        .await
        .unwrap();

        let result = archive(&pool, person.id, workspace_id).await;
        assert!(matches!(
            result,
            Err(ArchivePersonError::HasCurrentOrFutureContract)
        ));

        let still_active = find_by_id_and_workspace(&pool, person.id, workspace_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            still_active.status, "active",
            "a rejected archive must not change the person's status"
        );
    }
}
