//! Orders from the open project (T12.11, ADR-0213; spec BLD-029): the project's order data as
//! the order service takes it, and the action creating an order on the connected server.

use seized_core::prod_order::{DeepLink, NewOrder, Order, OrderSource, WorkStep};

use crate::state::AppState;

/// How the components are listed (BLD-036).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListView {
    /// Flat.
    #[default]
    Single,
    /// By rail.
    Multi,
    /// Terminal strips only.
    Strips,
}

/// The order the production client shows, and where (BLD-031), with what the work list
/// shows: the item opened, the filter, the view and a search's hits (BLD-035, BLD-036).
#[derive(Debug, Clone, PartialEq)]
pub struct ProductionView {
    pub order: Order,
    pub step: Option<WorkStep>,
    pub enclosure: Option<String>,
    pub selected: Option<usize>,
    pub filter: seized_core::prod_work::Filter,
    pub view: ListView,
    pub hits: Option<Vec<usize>>,
    /// The barcode scanner (BLD-043): the code last scanned.
    pub scanner: seized_core::prod_devices::Scanner,
    /// The connections step's filter (BLD-037).
    pub connections: seized_core::prod_work::ConnectionFilter,
    /// The items marked for a bulk action (BLD-035), and whether a click marks.
    pub marked: std::collections::BTreeSet<usize>,
    pub marking: bool,
}

impl ProductionView {
    pub fn new(order: Order, step: Option<WorkStep>, enclosure: Option<String>) -> Self {
        ProductionView {
            filter: seized_core::prod_work::Filter {
                enclosure: enclosure.clone(),
                mounting_site: None,
            },
            order,
            step,
            enclosure,
            selected: None,
            view: ListView::Single,
            hits: None,
            scanner: Default::default(),
            connections: Default::default(),
            marked: Default::default(),
            marking: false,
        }
    }

    /// Whether the connections list shows cables only, which has columns of its own
    /// (BLD-037).
    pub fn lists_cables(&self) -> bool {
        self.connections.kind == Some(seized_core::prod_order::ConnectionKind::Cable)
    }
}

impl AppState {
    /// Opens the order link `url` names (BLD-031) on the connected server in the production
    /// client: the order by name (and workplace, when the link names one) opened for work, in the link's step at its
    /// enclosure. A link for another login is refused.
    pub fn open_order_link(&mut self, url: &str) -> Result<(), String> {
        let link = DeepLink::parse(url.trim())?;
        let c = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to the server first")?;
        let client = self.cloud_client(&c)?;
        if let Some(login) = link.login.as_deref() {
            let me = client.me()?;
            if !me.account.email.eq_ignore_ascii_case(login) {
                return Err(format!(
                    "The link is for {login}; you are signed in as {}",
                    me.account.email
                ));
            }
        }
        let found: Vec<_> = client
            .orders()?
            .into_iter()
            .filter(|o| o.name == link.order)
            .filter(|o| {
                link.workplace
                    .as_ref()
                    .is_none_or(|w| o.workplaces.iter().any(|x| x == w))
            })
            .collect();
        let summary = match found.as_slice() {
            [one] => one,
            [] => return Err(format!("There is no order {}", link.order)),
            _ => return Err(format!("Several orders are named {}", link.order)),
        };
        // Checked before the order is opened, so a link that does not fit leaves it alone.
        let order = client.order(&summary.id)?;
        if let Some(e) = &link.enclosure
            && !order.data.components.iter().any(|x| &x.enclosure == e)
            && !order.data.rails.iter().any(|x| &x.enclosure == e)
        {
            return Err(format!("{} has no enclosure {e}", order.name));
        }
        let id = summary.id.clone();
        if self.production_client.is_none() {
            self.set_production_mode(true);
        }
        self.production_open(&id)?;
        if let Some(v) = self.production.as_mut() {
            v.enclosure = link.enclosure;
        }
        if let Some(step) = link.step {
            self.production_enter(step)?;
        }
        Ok(())
    }

    /// The order data of the open project (BLD-029): its rails and ducts, devices and
    /// connections, device tags as the project shows them. The 3D models its layout draws go to
    /// `client`'s server first.
    pub fn production_order_source(
        &mut self,
        client: &seized_cloud::Client,
    ) -> Result<OrderSource, String> {
        let p = self.project.as_ref().ok_or("No project is open")?;
        let mut data =
            seized_core::prod_project::from_project(&p.session.doc, &self.completion(), &p.name());
        let models = seized_store::models::models_dir(&p.path);
        crate::prod_scene::send_models(client, &data, &models)?;
        self.send_order_pages(client, &mut data)?;
        Ok(OrderSource::Data { data })
    }

    /// Creates order `name` for workplaces `workplaces` from the open project on the
    /// connected server; its id.
    pub fn create_production_order(
        &mut self,
        name: &str,
        workplaces: Vec<String>,
    ) -> Result<String, String> {
        let c = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to the server first")?;
        let client = self.cloud_client(&c)?;
        let order = client.create_order(&NewOrder {
            name: name.to_string(),
            source: self.production_order_source(&client)?,
            workplaces,
        })?;
        Ok(order.id)
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    r.register(
        ActionDef::new(
            "tools.production_client",
            "Production client",
            "Switch to the production client for the workshop (BLD-051)",
        ),
        |s: &mut AppState, _| {
            s.set_production_mode(true);
            Ok(())
        },
    );
    const LINK: &[Param] = &[Param::required("Link", "The order link")];
    r.register(
        ActionDef::new(
            "production.open_link",
            "Open an order link",
            "Open the production order a link names, in its work step at its enclosure (BLD-031)",
        )
        .params(LINK)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let link = ctx.get("Link").unwrap_or_default().to_string();
            s.open_order_link(&link).map_err(ActionError::Failed)
        },
    );
    const CREATE: &[Param] = &[
        Param::required("Name", "The order's name"),
        Param::optional("Workplace", "The workplace it is assigned to", ""),
    ];
    r.register(
        ActionDef::new(
            "production.create_order",
            "Create a production order",
            "Create a production order from the open project on the connected server (BLD-029)",
        )
        .params(CREATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let name = ctx.get("Name").unwrap_or_default().to_string();
            let workplaces: Vec<String> = ctx
                .get("Workplace")
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .map(|w| vec![w.to_string()])
                .unwrap_or_default();
            let id = s
                .create_production_order(&name, workplaces)
                .map_err(ActionError::Failed)?;
            ctx.set(seized_core::action::RESULT, id);
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::cloud::{NewAccount, Transport};
    use seized_core::cloud_access::Role;
    use seized_core::prod_order::{NewOrder, OrderSource, WorkStep, template};

    #[test]
    fn the_sample_link_opens_the_order_in_the_connections_step_at_the_enclosure() {
        // BLD-031 AC.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let admin = seized_cloud::Client::with(server.clone(), &admin);
        let ann = admin
            .add_account(&NewAccount {
                email: "ann@example.com".into(),
                name: "Ann".into(),
                role: Role::User,
            })
            .unwrap();
        let token = admin.token_for(&ann.id, None).unwrap().secret;
        admin
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec!["Bench 3".into()],
            })
            .unwrap();
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token,
            },
        )
        .unwrap();
        let link = "https://orders.example.com/?login=ann@example.com&workplace=Bench%203&order=Cabinet%201&enclosure=%2BCAB&processStep=connections";
        let mut ctx = seized_core::action::ActionContext::from([("Link", link)]);
        s.run_action(
            Some(seized_core::action::Channel::Script),
            "production.open_link",
            &mut ctx,
        )
        .unwrap();
        let v = s.production.as_ref().unwrap();
        assert_eq!(v.order.name, "Cabinet 1");
        assert_eq!(v.step, Some(WorkStep::Connections));
        assert_eq!(v.enclosure.as_deref(), Some("+CAB"));
        assert_eq!(v.order.in_use_by.as_deref(), Some(ann.id.as_str()));
        // Another login, workplace or enclosure is refused.
        for bad in [
            link.replace("login=ann", "login=bob"),
            link.replace("Bench%203", "Bench%209"),
            link.replace("%2BCAB", "%2BXYZ"),
        ] {
            assert!(s.open_order_link(&bad).is_err(), "{bad}");
        }
    }
}
