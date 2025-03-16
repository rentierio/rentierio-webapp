from flask import Flask
from flask_sqlalchemy import SQLAlchemy
from flask_login import LoginManager, current_user
from flask_cors import CORS

# Inicializace databáze a přihlašování
db = SQLAlchemy()
login_manager = LoginManager()

def create_app():
    app = Flask(__name__)
    app.config['SQLALCHEMY_DATABASE_URI'] = 'sqlite:///main_database.db'
    app.config['SECRET_KEY'] = 'asdasdasdasdasdasdasdasdasd'

    CORS(app)

    from .models import db, User, Notification
    db.init_app(app)

    with app.app_context():
        try:
            db.create_all()
        except Exception as exception:
            print("❌ Chyba při vytváření tabulek: " + str(exception))
        finally:
            print("✅ Databázové tabulky vytvořeny nebo již existují.")

    login_manager = LoginManager()
    login_manager.login_view = 'auth.login'
    login_manager.init_app(app)

    @login_manager.user_loader
    def load_user(user_id):
        """Načtení uživatele podle ID"""
        from app.models import User
        return User.query.get(int(user_id))

    # 📌 Registrace Blueprintů
    from app.main.routes import main_bp
    from app.auth.auth import auth_bp
    from app.admin.routes import admin_bp
    from app.apartments.routes import apartments_bp
    from app.payments.routes import payments_bp

    app.register_blueprint(main_bp)  
    app.register_blueprint(auth_bp, url_prefix='/auth')
    app.register_blueprint(admin_bp, url_prefix='/admin')
    app.register_blueprint(apartments_bp, url_prefix='/apartments')
    app.register_blueprint(payments_bp, url_prefix='/payments') # Správa bytů

    # 📌 Registrace filtrů pro šablony (pokud stále potřebuješ)
    from app.filters import json_loads_filter, apartment_name_filter, user_name_filter, unpaid_rent_count, paid_rent_count

    app.add_template_filter(json_loads_filter, 'json_loads')
    app.add_template_filter(apartment_name_filter, 'apartment_name')
    app.add_template_filter(user_name_filter, 'user_name')
    app.add_template_filter(unpaid_rent_count, 'unpaid_rent_count')
    app.add_template_filter(paid_rent_count, 'paid_rent_count')


    # 📌 Kontextový procesor pro zpřístupnění dat ve všech šablonách
    @app.context_processor
    def inject_user():
        """Přidání informací o uživateli do všech šablon"""
        from app.models import Notification
        if current_user.is_authenticated:
            notifications = Notification.all_msgs_by_recipient(current_user.id)
            return {
                'current_user': current_user,
                'user_name': current_user.username,
                'is_admin': current_user.has_role('admin'),
                'is_tenant': current_user.has_role('tenant'),
                'user_notifications': notifications
            }
        return {
            'current_user': None,
            'user_name': "Nejste přihlášen",
            'is_admin': False,
            'is_tenant': False,
            'user_notifications': []
        }

    return app
