from flask_sqlalchemy import SQLAlchemy
from flask_login import UserMixin
from datetime import datetime, timezone, timedelta
import json

db = SQLAlchemy()

class BaseModel(db.Model):
    __abstract__ = True
    id = db.Column(db.Integer, primary_key=True, autoincrement=True)


class User(db.Model, UserMixin):
    """Model uživatele s rolemi"""
    id = db.Column(db.Integer, primary_key=True)
    username = db.Column(db.String(150), unique=True, nullable=False)
    password = db.Column(db.String(150), nullable=False)
    roles = db.Column(db.String(150), default="tenant")  # "admin" nebo "tenant"

    def set_roles(self, roles):
        """Set user roles from a list of roles."""
        self.roles = ','.join(roles)

    def get_roles(self):
        """Get user roles as a list."""
        return self.roles.split(',')
    
    def has_role(self, role):
        """Check if user has a role."""
        return role in self.get_roles()
    
    def unset_role(self, role):
        """Remove a role from user."""
        roles = self.get_roles()
        if role in roles:
            roles.remove(role)
            self.set_roles(roles)

    def __repr__(self):
        return f'<User {self.username}>'


class Apartment(BaseModel):
    """Model bytové jednotky"""
    name = db.Column(db.String(150), nullable=False, unique=True)
    address = db.Column(db.String(250), nullable=False)
    rent_amount = db.Column(db.Float, nullable=False)  # Výše nájmu
    due_date = db.Column(db.Integer, nullable=False)  # Den splatnosti (např. 15. den v měsíci)
    tenant_id = db.Column(db.Integer, db.ForeignKey('user.id'))  # Nájemník
    tenant = db.relationship('User', backref='apartments')

    def __repr__(self):
        return f'<Apartment {self.name}, Rent: {self.rent_amount}, Due: {self.due_date}>'


class Payment(BaseModel):
    """Model plateb nájemníků"""
    amount = db.Column(db.Float, nullable=False)
    date = db.Column(db.DateTime, default=lambda: datetime.now(timezone.utc) + timedelta(hours=2))
    apartment_id = db.Column(db.Integer, db.ForeignKey('apartment.id'))
    apartment = db.relationship('Apartment', backref='payments')

    def __repr__(self):
        return f'<Payment {self.amount} for Apartment {self.apartment_id}>'


class Notification(BaseModel):
    """Model oznámení pro uživatele (např. o platbách)"""
    text = db.Column(db.String(500))
    sender_id = db.Column(db.Integer, db.ForeignKey('user.id'))
    recipients = db.Column(db.Text, default=json.dumps([]))  # Seznam uživatelů (JSON pole)
    timestamp = db.Column(db.DateTime, default=lambda: datetime.now(timezone.utc) + timedelta(hours=2))
    actions = db.Column(db.Text, default=json.dumps([]))

    sender = db.relationship('User', foreign_keys=[sender_id])

    def __repr__(self):
        return f'<Notification {self.text}>'

    @staticmethod
    def all_msgs_by_recipient(user_id):
        notifications = Notification.query.all()
        # Filtrování oznámení podle příjemce
        return [n for n in notifications if user_id in json.loads(n.recipients)]
